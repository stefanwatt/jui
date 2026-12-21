//! GPUI `RootView` rendering retained DOM nodes, styles, events, and focusable `<input>`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FocusHandle, KeyDownEvent, MouseButton, Render,
    Window, div, prelude::*, px, rgb,
};
use parking_lot::Mutex;

use crate::dom::{DomArena, ElementData, NodeKind};
use crate::protocol::{EVENT_CLICK, EVENT_INPUT, EVENT_KEYDOWN, decode_commands};
use crate::style::resolve_element_style;

/// C callback invoked when the GPUI window is open and ready for initial mount.
pub type JuiOnReadyCb = extern "C" fn();

/// C callback invoked on the GPUI UI thread when a DOM event fires.
pub type JuiOnEventCb = extern "C" fn(
    callback_id: u32,
    event_type: u8,
    payload_ptr: *const u8,
    payload_len: u32,
);

/// C callback invoked on the GPUI UI thread for tasks scheduled via `jui_dispatch_main`.
pub type JuiDispatchCb = extern "C" fn(task_id: u32);

/// Thread-safe bridge between C FFI entry points and the GPUI UI thread.
///
/// None of the C FFI functions (`jui_flush_commands`, `jui_dispatch_main`, `jui_quit`)
/// ever borrow GPUI's `App` or `RootView`; they only push into these short-locked
/// queues and send a non-blocking wakeup signal, guaranteeing 100% re-entrancy safety.
pub struct HostBridge {
    pending_commands: Mutex<Vec<Vec<u8>>>,
    pending_dispatches: Mutex<Vec<u32>>,
    quit_requested: AtomicBool,
    wakeup_tx: async_channel::Sender<()>,
}

impl HostBridge {
    pub fn new(wakeup_tx: async_channel::Sender<()>) -> Self {
        Self {
            pending_commands: Mutex::new(Vec::new()),
            pending_dispatches: Mutex::new(Vec::new()),
            quit_requested: AtomicBool::new(false),
            wakeup_tx,
        }
    }

    pub fn push_commands(&self, buf: Vec<u8>) {
        if buf.is_empty() {
            return;
        }
        self.pending_commands.lock().push(buf);
        let _ = self.wakeup_tx.try_send(());
    }

    pub fn take_commands(&self) -> Vec<Vec<u8>> {
        let mut guard = self.pending_commands.lock();
        std::mem::take(&mut *guard)
    }

    pub fn push_dispatch(&self, task_id: u32) {
        self.pending_dispatches.lock().push(task_id);
        let _ = self.wakeup_tx.try_send(());
    }

    pub fn take_dispatches(&self) -> Vec<u32> {
        let mut guard = self.pending_dispatches.lock();
        std::mem::take(&mut *guard)
    }

    pub fn request_quit(&self) {
        self.quit_requested.store(true, Ordering::SeqCst);
        let _ = self.wakeup_tx.try_send(());
    }

    pub fn is_quit_requested(&self) -> bool {
        self.quit_requested.load(Ordering::SeqCst)
    }
}

/// Top-level GPUI view owning the retained [`DomArena`] and input focus state.
pub struct RootView {
    pub dom: DomArena,
    pub focus_handle: FocusHandle,
    pub focused_input_id: Option<u32>,
    pub bridge: Arc<HostBridge>,
    pub on_event: Option<JuiOnEventCb>,
}

impl RootView {
    pub fn new(
        focus_handle: FocusHandle,
        bridge: Arc<HostBridge>,
        on_event: Option<JuiOnEventCb>,
    ) -> Self {
        Self {
            dom: DomArena::new(),
            focus_handle,
            focused_input_id: None,
            bridge,
            on_event,
        }
    }

    /// Decodes and applies a batch of queued binary command buffers.
    pub fn apply_command_buffers(&mut self, buffers: Vec<Vec<u8>>) {
        for buf in buffers {
            match decode_commands(&buf) {
                Ok(commands) => {
                    for cmd in commands {
                        self.dom.apply_command(cmd);
                    }
                }
                Err(err) => {
                    eprintln!("[jui-gpui] command decode error: {err}");
                }
            }
        }
        // Clear focus if the focused `<input>` node was removed.
        if let Some(id) = self.focused_input_id {
            if !self.dom.contains(id) {
                self.focused_input_id = None;
            }
        }
    }

    fn render_node(&self, node_id: u32, cx: &Context<Self>) -> Option<AnyElement> {
        let node = self.dom.get(node_id)?;
        match &node.kind {
            NodeKind::Text(text) => {
                if text.is_empty() {
                    None
                } else {
                    Some(text.clone().into_any_element())
                }
            }
            NodeKind::Anchor => None,
            NodeKind::Element(el) => self.render_element(node_id, el, cx),
        }
    }

    fn render_element(
        &self,
        node_id: u32,
        el: &ElementData,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if el.tag == "comment" {
            return None;
        }

        if el.tag == "input" {
            return Some(self.render_input(node_id, el, cx));
        }

        let inline_style = el.attrs.get("style").map(String::as_str);
        let resolved = resolve_element_style(
            &el.tag,
            &el.classes,
            inline_style,
            self.dom.css_rules(),
            false,
        );

        let mut container = div().id(ElementId::Integer(node_id as u64));
        container = resolved.base.apply_to(container);

        if !resolved.hover.is_empty() {
            let hover_block = resolved.hover;
            container = container.hover(move |s| hover_block.apply_to(s));
        }

        if el.events.contains_key(&EVENT_CLICK) {
            let view = cx.entity().clone();
            container = container.on_click(move |_event, _window, cx| {
                let info = view.read(cx);
                let cb_id = info.dom.get_event_callback(node_id, EVENT_CLICK);
                let on_event = info.on_event;
                let bridge = info.bridge.clone();
                // Borrow of `RootView` ends before invoking C callback.
                if let Some(callback_id) = cb_id {
                    invoke_event_and_drain(&view, &bridge, on_event, callback_id, EVENT_CLICK, "", cx);
                }
            });
        }

        // Coalesce consecutive non-empty text children so interpolated text like
        // `<p>Count: {count} (doubled = {doubled})</p>` lays out as one continuous run.
        let mut rendered_children: Vec<AnyElement> = Vec::with_capacity(el.children.len());
        let mut pending_text = String::new();

        for &child_id in &el.children {
            if let Some(child_node) = self.dom.get(child_id) {
                match &child_node.kind {
                    NodeKind::Text(t) => {
                        if !t.is_empty() {
                            pending_text.push_str(t);
                        }
                    }
                    NodeKind::Anchor => {
                        // Structural anchors render nothing and must not split adjacent text.
                    }
                    NodeKind::Element(_) => {
                        if !pending_text.is_empty() {
                            rendered_children
                                .push(std::mem::take(&mut pending_text).into_any_element());
                        }
                        if let Some(child_el) = self.render_node(child_id, cx) {
                            rendered_children.push(child_el);
                        }
                    }
                }
            }
        }
        if !pending_text.is_empty() {
            rendered_children.push(pending_text.into_any_element());
        }

        container = container.children(rendered_children);
        Some(container.into_any_element())
    }

    fn render_input(&self, node_id: u32, el: &ElementData, cx: &Context<Self>) -> AnyElement {
        let is_focused = self.focused_input_id == Some(node_id);
        let value = el.attrs.get("value").map(String::as_str).unwrap_or("");
        let placeholder = el
            .attrs
            .get("placeholder")
            .map(String::as_str)
            .unwrap_or("");
        let inline_style = el.attrs.get("style").map(String::as_str);

        let resolved = resolve_element_style(
            &el.tag,
            &el.classes,
            inline_style,
            self.dom.css_rules(),
            is_focused,
        );

        let mut input_el = div().id(ElementId::Integer(node_id as u64));
        input_el = resolved.base.apply_to(input_el);

        if !resolved.hover.is_empty() {
            let hover_block = resolved.hover;
            input_el = input_el.hover(move |s| hover_block.apply_to(s));
        }

        // Clicking an `<input>` focuses it and stops propagation so the root click handler
        // doesn't immediately blur it.
        let view = cx.entity().clone();
        input_el = input_el.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            let (cb_id, on_event, bridge) = view.update(cx, |this, cx| {
                this.focused_input_id = Some(node_id);
                this.focus_handle.focus(window, cx);
                cx.notify();
                (
                    this.dom.get_event_callback(node_id, EVENT_CLICK),
                    this.on_event,
                    this.bridge.clone(),
                )
            });
            if let Some(callback_id) = cb_id {
                invoke_event_and_drain(&view, &bridge, on_event, callback_id, EVENT_CLICK, "", cx);
            }
        });

        // Render text content (or placeholder) + visible caret bar when focused.
        if value.is_empty() {
            if is_focused {
                input_el = input_el.child(div().w(px(1.5)).h(px(16.0)).bg(rgb(0x89b4fa)));
            }
            if !placeholder.is_empty() {
                input_el = input_el.child(
                    div()
                        .text_color(rgb(0x6c7086))
                        .child(placeholder.to_owned()),
                );
            } else if !is_focused {
                input_el = input_el.child(" ");
            }
        } else {
            input_el = input_el.child(value.to_owned());
            if is_focused {
                input_el = input_el.child(div().w(px(1.5)).h(px(16.0)).ml(px(1.0)).bg(rgb(0x89b4fa)));
            }
        }

        input_el.into_any_element()
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root_children: Vec<AnyElement> = self
            .dom
            .root_children()
            .iter()
            .filter_map(|&id| self.render_node(id, cx))
            .collect();

        let view_for_mouse = cx.entity().clone();
        let view_for_key = cx.entity().clone();

        div()
            .id("jui-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x11111b))
            .text_color(rgb(0xcdd6f4))
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, move |_ev, _window, cx| {
                view_for_mouse.update(cx, |this, cx| {
                    if this.focused_input_id.take().is_some() {
                        cx.notify();
                    }
                });
            })
            .on_key_down(move |event: &KeyDownEvent, _window, cx| {
                handle_key_down(&view_for_key, event, cx);
            })
            .children(root_children)
    }
}

fn handle_key_down(view: &Entity<RootView>, event: &KeyDownEvent, cx: &mut App) {
    let key = event.keystroke.key.clone();
    let key_char = event.keystroke.key_char.clone();
    let mods = event.keystroke.modifiers;

    // Optional clipboard text for Ctrl+V / Cmd+V paste.
    let pasted_text = if (mods.control || mods.platform) && key.eq_ignore_ascii_case("v") {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .map(|t| t.replace(['\r', '\n'], " "))
    } else {
        None
    };

    // Perform state update while briefly holding `RootView`, then release BEFORE firing callbacks.
    let action = view.update(cx, |this, cx| {
        let input_id = this.focused_input_id?;
        if !this.dom.contains(input_id) {
            this.focused_input_id = None;
            return None;
        }

        let mut value = this
            .dom
            .get_attr(input_id, "value")
            .unwrap_or("")
            .to_owned();
        let mut text_changed = false;

        if let Some(paste) = pasted_text {
            if !paste.is_empty() {
                value.push_str(&paste);
                text_changed = true;
            }
        } else if key == "backspace" {
            if value.pop().is_some() {
                text_changed = true;
            }
        } else if key == "escape" {
            this.focused_input_id = None;
            cx.notify();
        } else if key == "enter" || key == "tab" {
            // Do not insert newline/tab into single-line input; still dispatch KEYDOWN below.
        } else if !mods.control && !mods.platform && !mods.alt {
            if let Some(ch) = key_char.as_deref() {
                if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                    value.push_str(ch);
                    text_changed = true;
                }
            } else if key == "space" {
                value.push(' ');
                text_changed = true;
            } else if key.chars().count() == 1 && !key.chars().all(|c| c.is_control()) {
                if mods.shift {
                    value.push_str(&key.to_uppercase());
                } else {
                    value.push_str(&key);
                }
                text_changed = true;
            }
        }

        if text_changed {
            this.dom.set_attr_direct(input_id, "value", value.clone());
            cx.notify();
        }

        let input_cb = if text_changed {
            this.dom.get_event_callback(input_id, EVENT_INPUT)
        } else {
            None
        };
        let keydown_cb = this.dom.find_event_callback_bubbling(input_id, EVENT_KEYDOWN);
        let on_event = this.on_event;
        let bridge = this.bridge.clone();

        Some((input_cb, value, keydown_cb, on_event, bridge))
    });

    // `RootView` borrow is completely released here!
    if let Some((input_cb, new_value, keydown_cb, on_event, bridge)) = action {
        if let Some(cb_id) = input_cb {
            invoke_event_and_drain(view, &bridge, on_event, cb_id, EVENT_INPUT, &new_value, cx);
        }
        if let Some(cb_id) = keydown_cb {
            invoke_event_and_drain(view, &bridge, on_event, cb_id, EVENT_KEYDOWN, &key, cx);
        }
    }
}

/// Invokes the Java `on_event` callback with NO active borrow on `RootView`, then
/// synchronously drains and applies any commands flushed during the callback.
pub fn invoke_event_and_drain(
    view: &Entity<RootView>,
    bridge: &Arc<HostBridge>,
    on_event: Option<JuiOnEventCb>,
    callback_id: u32,
    event_type: u8,
    payload: &str,
    cx: &mut App,
) {
    if let Some(cb) = on_event {
        cb(callback_id, event_type, payload.as_ptr(), payload.len() as u32);
    }

    drain_pending_into_view(view, bridge, cx);
}

/// Drains any queued command buffers into `RootView` and triggers a GPUI redraw if needed.
pub fn drain_pending_into_view(
    view: &Entity<RootView>,
    bridge: &Arc<HostBridge>,
    cx: &mut App,
) {
    let cmds = bridge.take_commands();
    if !cmds.is_empty() {
        view.update(cx, |this, cx| {
            this.apply_command_buffers(cmds);
            cx.notify();
        });
    }
    if bridge.is_quit_requested() {
        cx.quit();
    }
}
