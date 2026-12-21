//! GPUI `RootView` rendering retained DOM nodes, styles, events, focus, and scroll containers.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FocusHandle, KeyDownEvent, KeyUpEvent, MouseButton,
    Overflow, Render, ScrollHandle, Window, div, prelude::*, px, rgb,
};
use parking_lot::Mutex;

use crate::dom::{DomArena, NodeKind};
use crate::protocol::{
    EVENT_BLUR, EVENT_CLICK, EVENT_FOCUS, EVENT_INPUT, EVENT_KEYDOWN, EVENT_KEYUP, decode_commands,
};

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

/// Encodes a keyboard event payload as `key|ctrl|shift|alt|meta`.
///
/// Java's `KeyEvent.fromPayload` accepts both this structured form and legacy
/// plain key names (e.g. `"enter"`).
pub fn encode_key_payload(
    key: &str,
    ctrl: bool,
    shift: bool,
    alt: bool,
    meta: bool,
) -> String {
    format!(
        "{key}|{}|{}|{}|{}",
        u8::from(ctrl),
        u8::from(shift),
        u8::from(alt),
        u8::from(meta)
    )
}

struct PendingEvent {
    callback_id: u32,
    event_type: u8,
    payload: String,
}

/// Top-level GPUI view owning the retained [`DomArena`], focus state, and scroll handles.
pub struct RootView {
    pub dom: DomArena,
    pub focus_handle: FocusHandle,
    pub focused_node_id: Option<u32>,
    pub scroll_handles: HashMap<u32, ScrollHandle>,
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
            focused_node_id: None,
            scroll_handles: HashMap::new(),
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
        // Clear focus if the focused node was removed.
        if let Some(id) = self.focused_node_id {
            if !self.dom.contains(id) {
                self.focused_node_id = None;
            }
        }
        // Prune scroll handles for removed nodes.
        self.scroll_handles.retain(|id, _| self.dom.contains(*id));
    }

    fn set_focus_with_events(
        &mut self,
        new_focus: Option<u32>,
        pending: &mut Vec<PendingEvent>,
    ) {
        let old = self.focused_node_id;
        let new = new_focus.filter(|id| self.dom.contains(*id));
        if old == new {
            return;
        }
        if let Some(old_id) = old {
            if self.dom.contains(old_id) {
                if let Some(cb) = self.dom.get_event_callback(old_id, EVENT_BLUR) {
                    pending.push(PendingEvent {
                        callback_id: cb,
                        event_type: EVENT_BLUR,
                        payload: String::new(),
                    });
                }
            }
        }
        self.focused_node_id = new;
        if let Some(new_id) = new {
            if let Some(cb) = self.dom.get_event_callback(new_id, EVENT_FOCUS) {
                pending.push(PendingEvent {
                    callback_id: cb,
                    event_type: EVENT_FOCUS,
                    payload: String::new(),
                });
            }
        }
    }

    fn render_node(&mut self, node_id: u32, cx: &Context<Self>) -> Option<AnyElement> {
        match self.dom.get(node_id).map(|node| &node.kind) {
            None => return None,
            Some(NodeKind::Text(text)) => {
                if text.is_empty() {
                    return None;
                }
                return Some(text.clone().into_any_element());
            }
            Some(NodeKind::Anchor) => return None,
            Some(NodeKind::Element(_)) => {}
        }
        self.render_element(node_id, cx)
    }

    fn render_element(&mut self, node_id: u32, cx: &Context<Self>) -> Option<AnyElement> {
        let tag = match self.dom.get(node_id) {
            Some(node) => match &node.kind {
                NodeKind::Element(el) => el.tag.clone(),
                _ => return None,
            },
            None => return None,
        };

        if tag == "comment" {
            return None;
        }
        if tag == "input" {
            return Some(self.render_input(node_id, cx));
        }

        let is_focused = self.focused_node_id == Some(node_id);
        let resolved = self.dom.resolve_node_style(node_id, is_focused);
        let scroll_y = resolved.base.overflow_y == Some(Overflow::Scroll);
        let scroll_x = resolved.base.overflow_x == Some(Overflow::Scroll);

        let mut container = div().id(ElementId::Integer(node_id as u64));
        container = resolved.base.apply_to(container);

        if scroll_y || scroll_x {
            let handle = self
                .scroll_handles
                .entry(node_id)
                .or_default()
                .clone();
            if scroll_y {
                container = container.overflow_y_scroll();
            }
            if scroll_x {
                container = container.overflow_x_scroll();
            }
            container = container.track_scroll(&handle);
        }

        if !resolved.hover.is_empty() {
            let hover_block = resolved.hover;
            container = container.hover(move |s| hover_block.apply_to(s));
        }

        let focusable = self.dom.is_focusable(node_id);
        let (has_click, children) = match self.dom.get(node_id) {
            Some(node) => match &node.kind {
                NodeKind::Element(el) => (
                    el.events.contains_key(&EVENT_CLICK),
                    el.children.clone(),
                ),
                _ => (false, Vec::new()),
            },
            None => return None,
        };

        if focusable {
            let view = cx.entity().clone();
            container = container.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                let (pending, on_event, bridge) = view.update(cx, |this, cx| {
                    let mut pending = Vec::new();
                    if this.focused_node_id != Some(node_id) {
                        this.set_focus_with_events(Some(node_id), &mut pending);
                        cx.notify();
                    }
                    this.focus_handle.focus(window, cx);
                    (pending, this.on_event, this.bridge.clone())
                });
                invoke_pending_events(&view, &bridge, on_event, pending, cx);
            });
        }

        if has_click {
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
        let mut rendered_children: Vec<AnyElement> = Vec::with_capacity(children.len());
        let mut pending_text = String::new();

        enum ChildKind {
            Text(String),
            Anchor,
            Element,
        }

        for child_id in children {
            let kind = match self.dom.get(child_id).map(|n| &n.kind) {
                Some(NodeKind::Text(t)) => ChildKind::Text(t.clone()),
                Some(NodeKind::Anchor) => ChildKind::Anchor,
                Some(NodeKind::Element(_)) => ChildKind::Element,
                None => continue,
            };
            match kind {
                ChildKind::Text(t) => {
                    if !t.is_empty() {
                        pending_text.push_str(&t);
                    }
                }
                ChildKind::Anchor => {
                    // Structural anchors render nothing and must not split adjacent text.
                }
                ChildKind::Element => {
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
        if !pending_text.is_empty() {
            rendered_children.push(pending_text.into_any_element());
        }

        container = container.children(rendered_children);
        Some(container.into_any_element())
    }

    fn render_input(&mut self, node_id: u32, cx: &Context<Self>) -> AnyElement {
        let is_focused = self.focused_node_id == Some(node_id);
        let resolved = self.dom.resolve_node_style(node_id, is_focused);
        let (value, placeholder) = match self.dom.get(node_id) {
            Some(node) => match &node.kind {
                NodeKind::Element(el) => (
                    el.attrs.get("value").cloned().unwrap_or_default(),
                    el.attrs.get("placeholder").cloned().unwrap_or_default(),
                ),
                _ => (String::new(), String::new()),
            },
            None => (String::new(), String::new()),
        };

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
            let (pending, cb_id, on_event, bridge) = view.update(cx, |this, cx| {
                let mut pending = Vec::new();
                if this.focused_node_id != Some(node_id) {
                    this.set_focus_with_events(Some(node_id), &mut pending);
                    cx.notify();
                }
                this.focus_handle.focus(window, cx);
                (
                    pending,
                    this.dom.get_event_callback(node_id, EVENT_CLICK),
                    this.on_event,
                    this.bridge.clone(),
                )
            });
            invoke_pending_events(&view, &bridge, on_event, pending, cx);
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
                        .child(placeholder),
                );
            } else if !is_focused {
                input_el = input_el.child(" ");
            }
        } else {
            input_el = input_el.child(value);
            if is_focused {
                input_el = input_el
                    .child(div().w(px(1.5)).h(px(16.0)).ml(px(1.0)).bg(rgb(0x89b4fa)));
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
            .to_vec()
            .into_iter()
            .filter_map(|id| self.render_node(id, cx))
            .collect();

        let view_for_mouse = cx.entity().clone();
        let view_for_key_down = cx.entity().clone();
        let view_for_key_up = cx.entity().clone();

        div()
            .id("jui-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x11111b))
            .text_color(rgb(0xcdd6f4))
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, move |_ev, window, cx| {
                let (pending, on_event, bridge) = view_for_mouse.update(cx, |this, cx| {
                    this.focus_handle.focus(window, cx);
                    let mut pending = Vec::new();
                    if this.focused_node_id.is_some() {
                        this.set_focus_with_events(None, &mut pending);
                        cx.notify();
                    }
                    (pending, this.on_event, this.bridge.clone())
                });
                invoke_pending_events(&view_for_mouse, &bridge, on_event, pending, cx);
            })
            .on_key_down(move |event: &KeyDownEvent, _window, cx| {
                handle_key_down(&view_for_key_down, event, cx);
            })
            .on_key_up(move |event: &KeyUpEvent, _window, cx| {
                handle_key_up(&view_for_key_up, event, cx);
            })
            .children(root_children)
    }
}

fn handle_key_down(view: &Entity<RootView>, event: &KeyDownEvent, cx: &mut App) {
    let key = event.keystroke.key.clone();
    let key_char = event.keystroke.key_char.clone();
    let mods = event.keystroke.modifiers;
    let ctrl = mods.control;
    let shift = mods.shift;
    let alt = mods.alt;
    let meta = mods.platform;
    let payload = encode_key_payload(&key, ctrl, shift, alt, meta);
    let key_lower = key.to_ascii_lowercase();

    // Optional clipboard text for Ctrl+V / Cmd+V paste.
    let pasted_text = if (ctrl || meta) && key_lower == "v" {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .map(|t| t.replace(['\r', '\n'], " "))
    } else {
        None
    };

    // Perform state update while briefly holding `RootView`, then release BEFORE firing callbacks.
    let (pending, input_cb, new_value, keydown_cb, on_event, bridge) =
        view.update(cx, |this, cx| {
            let mut pending = Vec::new();
            let key_dispatch_node = this.focused_node_id;

            // Global Tab / Shift+Tab focus cycling in DOM pre-order.
            if key_lower == "tab" && !ctrl && !alt && !meta {
                let next = this
                    .dom
                    .next_focusable_node(this.focused_node_id, shift);
                if next.is_some() {
                    this.set_focus_with_events(next, &mut pending);
                    cx.notify();
                }
            } else if key_lower == "escape" && this.focused_node_id.is_some() {
                this.set_focus_with_events(None, &mut pending);
                cx.notify();
            }

            // Text editing only applies to a focused `<input>`.
            let mut input_cb = None;
            let mut new_value = String::new();
            if let Some(focused) = this.focused_node_id {
                if !this.dom.contains(focused) {
                    this.focused_node_id = None;
                } else {
                    let tag = match this.dom.get(focused) {
                        Some(node) => match &node.kind {
                            NodeKind::Element(el) => el.tag.clone(),
                            _ => String::new(),
                        },
                        None => String::new(),
                    };
                    if tag == "input" {
                        let mut value = this
                            .dom
                            .get_attr(focused, "value")
                            .unwrap_or("")
                            .to_owned();
                        let mut text_changed = false;

                        if let Some(paste) = &pasted_text {
                            if !paste.is_empty() {
                                value.push_str(paste);
                                text_changed = true;
                            }
                        } else if key_lower == "backspace" {
                            if value.pop().is_some() {
                                text_changed = true;
                            }
                        } else if key_lower == "escape" {
                            // Focus already cleared above; do not edit.
                        } else if key_lower == "enter" || key_lower == "tab" {
                            // Do not insert newline/tab into single-line input; still dispatch KEYDOWN below.
                        } else if !ctrl && !meta && !alt {
                            if let Some(ch) = key_char.as_deref() {
                                if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                                    value.push_str(ch);
                                    text_changed = true;
                                }
                            } else if key_lower == "space" {
                                value.push(' ');
                                text_changed = true;
                            } else if key.chars().count() == 1
                                && !key.chars().all(|c| c.is_control())
                            {
                                if shift {
                                    value.push_str(&key.to_uppercase());
                                } else {
                                    value.push_str(&key);
                                }
                                text_changed = true;
                            }
                        }

                        if text_changed {
                            this.dom.set_attr_direct(focused, "value", value.clone());
                            cx.notify();
                            input_cb = this.dom.get_event_callback(focused, EVENT_INPUT);
                            new_value = value;
                        }
                    }
                }
            }

            let keydown_cb = this
                .dom
                .find_key_event_callback(key_dispatch_node, EVENT_KEYDOWN);
            let on_event = this.on_event;
            let bridge = this.bridge.clone();
            (pending, input_cb, new_value, keydown_cb, on_event, bridge)
        });

    // `RootView` borrow is completely released here!
    invoke_pending_events(view, &bridge, on_event, pending, cx);
    if let Some(cb_id) = input_cb {
        invoke_event_and_drain(view, &bridge, on_event, cb_id, EVENT_INPUT, &new_value, cx);
    }
    if let Some(cb_id) = keydown_cb {
        invoke_event_and_drain(view, &bridge, on_event, cb_id, EVENT_KEYDOWN, &payload, cx);
    }
}

fn handle_key_up(view: &Entity<RootView>, event: &KeyUpEvent, cx: &mut App) {
    let key = event.keystroke.key.clone();
    let mods = event.keystroke.modifiers;
    let payload = encode_key_payload(
        &key,
        mods.control,
        mods.shift,
        mods.alt,
        mods.platform,
    );
    let (keyup_cb, on_event, bridge) = {
        let info = view.read(cx);
        (
            info.dom
                .find_key_event_callback(info.focused_node_id, EVENT_KEYUP),
            info.on_event,
            info.bridge.clone(),
        )
    };
    if let Some(cb_id) = keyup_cb {
        invoke_event_and_drain(view, &bridge, on_event, cb_id, EVENT_KEYUP, &payload, cx);
    }
}

fn invoke_pending_events(
    view: &Entity<RootView>,
    bridge: &Arc<HostBridge>,
    on_event: Option<JuiOnEventCb>,
    pending: Vec<PendingEvent>,
    cx: &mut App,
) {
    for ev in pending {
        invoke_event_and_drain(
            view,
            bridge,
            on_event,
            ev.callback_id,
            ev.event_type,
            &ev.payload,
            cx,
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_structured_key_payload_with_modifiers() {
        assert_eq!(encode_key_payload("k", true, false, false, false), "k|1|0|0|0");
        assert_eq!(encode_key_payload("tab", false, true, false, false), "tab|0|1|0|0");
        assert_eq!(encode_key_payload("a", false, false, true, true), "a|0|0|1|1");
        assert_eq!(encode_key_payload("escape", false, false, false, false), "escape|0|0|0|0");
    }
}
