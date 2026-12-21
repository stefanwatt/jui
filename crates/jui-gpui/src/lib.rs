//! `jui-gpui`: GPUI native host, retained DOM, style engine, and C FFI bridge for JUI.
//!
//! Exports the exact C ABI defined in `SPEC.md`:
//! - [`jui_app_run`]
//! - [`jui_flush_commands`]
//! - [`jui_dispatch_main`]
//! - [`jui_quit`]

pub mod assets;
pub mod dom;
pub mod protocol;
pub mod render;
pub mod style;
pub mod text_input;

use std::sync::Arc;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use parking_lot::Mutex;

use crate::render::{HostBridge, JuiDispatchCb, JuiOnEventCb, JuiOnReadyCb, RootView};

/// Active host bridge shared across threads while `jui_app_run` is running.
static ACTIVE_BRIDGE: Mutex<Option<Arc<HostBridge>>> = Mutex::new(None);

fn active_bridge() -> Option<Arc<HostBridge>> {
    ACTIVE_BRIDGE.lock().clone()
}

/// Starts GPUI on the calling (main) thread and blocks until the application exits.
///
/// # Safety
/// - `title_ptr` must be valid for `title_len` bytes if `title_len > 0`.
/// - Callback function pointers must remain valid for the duration of `jui_app_run`.
#[no_mangle]
pub unsafe extern "C" fn jui_app_run(
    title_ptr: *const u8,
    title_len: u32,
    width: u32,
    height: u32,
    on_ready: Option<JuiOnReadyCb>,
    on_event: Option<JuiOnEventCb>,
    on_dispatch: Option<JuiDispatchCb>,
) {
    let title = if !title_ptr.is_null() && title_len > 0 {
        let slice = std::slice::from_raw_parts(title_ptr, title_len as usize);
        String::from_utf8_lossy(slice).into_owned()
    } else {
        "JUI App".to_owned()
    };

    let win_w = if width > 0 { width as f32 } else { 800.0 };
    let win_h = if height > 0 { height as f32 } else { 600.0 };

    let (wakeup_tx, wakeup_rx) = async_channel::unbounded::<()>();
    let bridge = Arc::new(HostBridge::new(wakeup_tx));
    *ACTIVE_BRIDGE.lock() = Some(bridge.clone());

    let bridge_for_run = bridge.clone();
    gpui_platform::application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let bridge_for_view = bridge_for_run.clone();
        let open_task = cx.open_window(window_options, move |window, cx| {
            cx.new(|cx| {
                let focus_handle = cx.focus_handle();
                focus_handle.focus(window, cx);
                RootView::new(focus_handle, bridge_for_view, on_event)
            })
        });

        cx.activate(true);

        // Foreground task on the GPUI main thread:
        // 1. Awaits window creation and obtains the root entity handle.
        // 2. Invokes `on_ready` with NO borrow on `RootView` or `App` held, then drains commands.
        // 3. Loops on `wakeup_rx` to handle `jui_dispatch_main`, `jui_flush_commands`, and `jui_quit`.
        let bridge_for_loop = bridge_for_run.clone();
        cx.spawn(async move |async_cx| {
            let window_handle = match open_task.await {
                Ok(handle) => handle,
                Err(err) => {
                    eprintln!("[jui-gpui] failed to open GPUI window: {err:#}");
                    let _ = async_cx.update(|cx| cx.quit());
                    return;
                }
            };

            let root_entity = match async_cx.update(|cx| window_handle.entity(cx)) {
                Ok(entity) => entity,
                Err(err) => {
                    eprintln!("[jui-gpui] failed to obtain root view entity: {err:#}");
                    let _ = async_cx.update(|cx| cx.quit());
                    return;
                }
            };

            let weak_root = root_entity.downgrade();

            // Invoke `on_ready` with NO active borrow on GPUI's `App` or `RootView`.
            if let Some(ready_cb) = on_ready {
                ready_cb();
            }

            // Immediately apply any commands flushed during `on_ready`.
            let initial_cmds = bridge_for_loop.take_commands();
            if !initial_cmds.is_empty() {
                let _ = weak_root.update(async_cx, |view, cx| {
                    view.apply_command_buffers(initial_cmds);
                    cx.notify();
                });
            }

            if bridge_for_loop.is_quit_requested() {
                let _ = async_cx.update(|cx| cx.quit());
                return;
            }

            // Also process any dispatches that may have been queued during `on_ready`.
            loop {
                let tasks = bridge_for_loop.take_dispatches();
                if !tasks.is_empty() {
                    if let Some(dispatch_cb) = on_dispatch {
                        for task_id in tasks {
                            dispatch_cb(task_id);
                        }
                    }
                    let cmds = bridge_for_loop.take_commands();
                    if !cmds.is_empty() {
                        let _ = weak_root.update(async_cx, |view, cx| {
                            view.apply_command_buffers(cmds);
                            cx.notify();
                        });
                    }
                    if bridge_for_loop.is_quit_requested() {
                        let _ = async_cx.update(|cx| cx.quit());
                        break;
                    }
                }

                if wakeup_rx.recv().await.is_err() {
                    break;
                }
                // Coalesce redundant wakeup signals.
                while wakeup_rx.try_recv().is_ok() {}

                if bridge_for_loop.is_quit_requested() {
                    let _ = async_cx.update(|cx| cx.quit());
                    break;
                }

                // 1. Run dispatched Java tasks with NO active borrow on `RootView`.
                let tasks = bridge_for_loop.take_dispatches();
                if !tasks.is_empty() {
                    if let Some(dispatch_cb) = on_dispatch {
                        for task_id in tasks {
                            dispatch_cb(task_id);
                        }
                    }
                }

                // 2. Drain and apply all pending DOM command buffers.
                let cmds = bridge_for_loop.take_commands();
                if !cmds.is_empty() {
                    let _ = weak_root.update(async_cx, |view, cx| {
                        view.apply_command_buffers(cmds);
                        cx.notify();
                    });
                }

                if bridge_for_loop.is_quit_requested() {
                    let _ = async_cx.update(|cx| cx.quit());
                    break;
                }
            }
        })
        .detach();
    });

    // Clear global bridge on clean exit.
    *ACTIVE_BRIDGE.lock() = None;
}

/// Flushes a little-endian binary command buffer of DOM mutations.
///
/// Copies the incoming bytes into the thread-safe pending queue and signals the GPUI
/// UI thread to apply them and redraw. Never panics on re-entrancy.
///
/// # Safety
/// - `buf_ptr` must be valid for `buf_len` bytes if `buf_len > 0`.
#[no_mangle]
pub unsafe extern "C" fn jui_flush_commands(buf_ptr: *const u8, buf_len: u32) {
    if buf_ptr.is_null() || buf_len == 0 {
        return;
    }
    let slice = std::slice::from_raw_parts(buf_ptr, buf_len as usize);
    let owned = slice.to_vec();
    if let Some(bridge) = active_bridge() {
        bridge.push_commands(owned);
    }
}

/// Thread-safe: schedules `on_dispatch(task_id)` to execute on the GPUI main UI thread.
#[no_mangle]
pub extern "C" fn jui_dispatch_main(task_id: u32) {
    if let Some(bridge) = active_bridge() {
        bridge.push_dispatch(task_id);
    }
}

/// Requests graceful shutdown of the GPUI application.
#[no_mangle]
pub extern "C" fn jui_quit() {
    if let Some(bridge) = active_bridge() {
        bridge.request_quit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::{DomArena, NodeKind};
    use crate::protocol::{
        OP_APPEND_CHILD, OP_CREATE_ELEMENT, OP_CREATE_TEXT, OP_REGISTER_CSS_RULE, OP_SET_ATTR,
        OP_SET_CLASS, decode_commands,
    };
    use crate::style::resolve_element_style;

    #[test]
    fn host_bridge_queues_commands_dispatches_and_quit_safely() {
        let (tx, rx) = async_channel::unbounded();
        let bridge = Arc::new(HostBridge::new(tx));

        bridge.push_commands(vec![1, 2, 3]);
        bridge.push_commands(vec![]); // empty ignored
        bridge.push_dispatch(42);
        bridge.push_dispatch(99);
        assert!(!bridge.is_quit_requested());
        bridge.request_quit();
        assert!(bridge.is_quit_requested());

        assert_eq!(bridge.take_commands(), vec![vec![1, 2, 3]]);
        assert!(bridge.take_commands().is_empty());
        assert_eq!(bridge.take_dispatches(), vec![42, 99]);
        assert!(bridge.take_dispatches().is_empty());
        // Wakeup notifications were delivered without blocking
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn end_to_end_binary_buffer_to_dom_and_resolved_styles() {
        let mut buf = Vec::new();
        // Register scoped CSS rule for `.btn.jui-demo` and `.btn.jui-demo:hover`
        let sel = ".btn.jui-demo";
        let props = "background-color: #313244; color: #cdd6f4; padding: 8px 14px; border-radius: 8px;";
        buf.push(OP_REGISTER_CSS_RULE);
        buf.extend_from_slice(&(sel.len() as u16).to_le_bytes());
        buf.extend_from_slice(sel.as_bytes());
        buf.extend_from_slice(&(props.len() as u32).to_le_bytes());
        buf.extend_from_slice(props.as_bytes());

        let hsel = ".btn.jui-demo:hover";
        let hprops = "background-color: #45475a;";
        buf.push(OP_REGISTER_CSS_RULE);
        buf.extend_from_slice(&(hsel.len() as u16).to_le_bytes());
        buf.extend_from_slice(hsel.as_bytes());
        buf.extend_from_slice(&(hprops.len() as u32).to_le_bytes());
        buf.extend_from_slice(hprops.as_bytes());

        // Create button #1 + text #2, attach to root #0
        buf.push(OP_CREATE_ELEMENT);
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&6u16.to_le_bytes());
        buf.extend_from_slice(b"button");

        buf.push(OP_SET_CLASS);
        buf.extend_from_slice(&1u32.to_le_bytes());
        let cls = "btn jui-demo font-bold";
        buf.extend_from_slice(&(cls.len() as u32).to_le_bytes());
        buf.extend_from_slice(cls.as_bytes());

        buf.push(OP_SET_ATTR);
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&5u16.to_le_bytes());
        buf.extend_from_slice(b"style");
        let inline = "color: #ffffff;";
        buf.extend_from_slice(&(inline.len() as u32).to_le_bytes());
        buf.extend_from_slice(inline.as_bytes());

        buf.push(OP_CREATE_TEXT);
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(b"+1");

        buf.push(OP_APPEND_CHILD);
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&2u32.to_le_bytes());

        buf.push(OP_APPEND_CHILD);
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());

        let mut dom = DomArena::new();
        for cmd in decode_commands(&buf).unwrap() {
            dom.apply_command(cmd);
        }

        assert_eq!(dom.root_children(), &[1]);
        let el = match &dom.get(1).unwrap().kind {
            NodeKind::Element(e) => e,
            _ => panic!("expected element"),
        };
        let resolved = resolve_element_style(
            &el.tag,
            &el.classes,
            el.attrs.get("style").map(String::as_str),
            dom.css_rules(),
            false,
        );
        assert_eq!(resolved.base.bg, Some(gpui::rgb(0x313244)));
        assert_eq!(resolved.base.text_color, Some(gpui::rgb(0xffffff))); // inline overrides CSS
        assert_eq!(resolved.base.font_weight, Some(gpui::FontWeight::BOLD)); // Tailwind applied
        assert_eq!(resolved.base.padding_top, Some(px(8.0).into()));
        assert_eq!(resolved.base.padding_left, Some(px(14.0).into()));
        assert_eq!(resolved.hover.bg, Some(gpui::rgb(0x45475a)));
    }
}

