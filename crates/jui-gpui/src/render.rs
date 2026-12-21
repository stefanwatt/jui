//! GPUI `RootView` rendering retained DOM nodes, styles, events, focus, and scroll containers.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    AlignItems, Anchor, AnyElement, App, ClipboardItem, Context, CursorStyle, Display, Div,
    ElementId, Entity, FlexDirection, FocusHandle, JustifyContent, KeyDownEvent, KeyUpEvent,
    Length, MouseButton, Overflow, Render, ScrollHandle, Stateful, Window, anchored, deferred, div,
    point, prelude::*, px, rgb,
};
use parking_lot::Mutex;

use crate::dom::{DomArena, NodeKind};
use crate::protocol::{
    Command, EVENT_BLUR, EVENT_CHANGE, EVENT_CLICK, EVENT_FOCUS, EVENT_INPUT, EVENT_KEYDOWN,
    EVENT_KEYUP, EVENT_MOUSEENTER, EVENT_MOUSELEAVE, EVENT_MOUSEDOWN, EVENT_MOUSEUP,
    decode_commands,
};
use crate::style::StyleBlock;
use crate::text_input::TextInputState;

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

struct KeyOutcome {
    pending: Vec<PendingEvent>,
    input_event: Option<(u32, String)>,
    change_event: Option<(u32, String)>,
    clipboard_write: Option<String>,
    keydown_cb: Option<u32>,
    on_event: Option<JuiOnEventCb>,
    bridge: Arc<HostBridge>,
}

#[derive(Debug, Clone)]
struct SelectOption {
    value: String,
    label: String,
}

/// Top-level GPUI view owning the retained [`DomArena`], focus state, and scroll handles.
pub struct RootView {
    pub dom: DomArena,
    pub focus_handle: FocusHandle,
    pub focused_node_id: Option<u32>,
    pub scroll_handles: HashMap<u32, ScrollHandle>,
    /// Per-node text editing state for `<input>` and `<textarea>`.
    pub text_inputs: HashMap<u32, TextInputState>,
    /// Currently open `<select>` dropdown node, if any.
    pub open_select: Option<u32>,
    pub select_active_index: usize,
    pub hovered_nodes: HashSet<u32>,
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
            text_inputs: HashMap::new(),
            open_select: None,
            select_active_index: 0,
            hovered_nodes: HashSet::new(),
            bridge,
            on_event,
        }
    }

    fn is_disabled(&self, node_id: u32) -> bool {
        self.dom.is_disabled(node_id)
    }

    fn is_checkbox_node(&self, node_id: u32) -> bool {
        match self.dom.tag_name(node_id) {
            Some("checkbox") => true,
            Some("input") => self
                .dom
                .get_attr(node_id, "type")
                .map(|t| t.eq_ignore_ascii_case("checkbox"))
                .unwrap_or(false),
            _ => false,
        }
    }

    fn ensure_text_input_state(&mut self, node_id: u32) {
        if self.text_inputs.contains_key(&node_id) {
            return;
        }
        let value = self.dom.get_attr(node_id, "value").unwrap_or("");
        self.text_inputs
            .insert(node_id, TextInputState::at_end(value));
    }

    fn select_options(&self, select_id: u32) -> Vec<SelectOption> {
        let children = match self.dom.get(select_id).map(|n| &n.kind) {
            Some(NodeKind::Element(el)) => el.children.clone(),
            _ => return Vec::new(),
        };
        let mut options = Vec::new();
        for child in children {
            if self.dom.tag_name(child) != Some("option") {
                continue;
            }
            let label = self.dom.text_content(child);
            let value = self
                .dom
                .get_attr(child, "value")
                .map(str::to_owned)
                .unwrap_or_else(|| label.clone());
            options.push(SelectOption { value, label });
        }
        options
    }

    fn toggle_checkbox_native(&mut self, node_id: u32) -> String {
        let currently = self
            .dom
            .get_attr(node_id, "checked")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let next = if currently { "false" } else { "true" };
        self.dom
            .set_attr_direct(node_id, "checked", next.to_string());
        next.to_string()
    }

    /// Applies a single command with controlled text-input value reconciliation.
    fn apply_command(&mut self, cmd: Command) {
        match cmd {
            Command::SetAttr {
                node_id,
                key,
                value,
            } if key.eq_ignore_ascii_case("value") => {
                let tag = self.dom.tag_name(node_id).map(str::to_owned);
                let is_text_control = matches!(tag.as_deref(), Some("input") | Some("textarea"))
                    && !self.is_checkbox_node(node_id);
                let previous = self.dom.get_attr(node_id, "value").map(str::to_owned);
                let next = value.clone();
                self.dom.apply_command(Command::SetAttr {
                    node_id,
                    key,
                    value,
                });
                if is_text_control {
                    if let Some(state) = self.text_inputs.get_mut(&node_id) {
                        let prev_str = previous.as_deref().unwrap_or("");
                        state.apply_value_set(prev_str, &next);
                    }
                }
            }
            Command::RemoveAttr { node_id, key } if key.eq_ignore_ascii_case("value") => {
                let is_text_control = matches!(
                    self.dom.tag_name(node_id),
                    Some("input") | Some("textarea")
                ) && !self.is_checkbox_node(node_id);
                self.dom.apply_command(Command::RemoveAttr { node_id, key });
                if is_text_control {
                    if let Some(state) = self.text_inputs.get_mut(&node_id) {
                        state.on_external_value_changed("");
                    }
                }
            }
            other => self.dom.apply_command(other),
        }
    }

    /// Decodes and applies a batch of queued binary command buffers.
    pub fn apply_command_buffers(&mut self, buffers: Vec<Vec<u8>>) {
        for buf in buffers {
            match decode_commands(&buf) {
                Ok(commands) => {
                    for cmd in commands {
                        self.apply_command(cmd);
                    }
                }
                Err(err) => {
                    eprintln!("[jui-gpui] command decode error: {err}");
                }
            }
        }
        // Clear focus if the focused node was removed or became non-focusable (e.g. disabled).
        if let Some(id) = self.focused_node_id {
            if !self.dom.is_focusable(id) {
                self.focused_node_id = None;
            }
        }
        // Prune per-node auxiliary state for removed nodes.
        self.scroll_handles.retain(|id, _| self.dom.contains(*id));
        self.text_inputs.retain(|id, _| self.dom.contains(*id));
        self.hovered_nodes.retain(|id| self.dom.contains(*id));
        if let Some(open_id) = self.open_select {
            if !self.dom.contains(open_id) || self.is_disabled(open_id) {
                self.open_select = None;
            }
        }
    }

    fn set_focus_with_events(
        &mut self,
        new_focus: Option<u32>,
        pending: &mut Vec<PendingEvent>,
    ) {
        let old = self.focused_node_id;
        let new = new_focus.filter(|id| self.dom.is_focusable(*id));
        if old == new {
            return;
        }
        if let Some(old_id) = old {
            if self.open_select == Some(old_id) {
                self.open_select = None;
            }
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
            if matches!(
                self.dom.tag_name(new_id),
                Some("input") | Some("textarea")
            ) && !self.is_checkbox_node(new_id)
            {
                self.ensure_text_input_state(new_id);
            }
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
        match tag.as_str() {
            "input" if self.is_checkbox_node(node_id) => {
                return Some(self.render_checkbox(node_id, cx));
            }
            "checkbox" => return Some(self.render_checkbox(node_id, cx)),
            "input" => return Some(self.render_input(node_id, cx)),
            "textarea" => return Some(self.render_textarea(node_id, cx)),
            "select" => return Some(self.render_select(node_id, cx)),
            "img" => return Some(self.render_img(node_id, cx)),
            "svg" => return Some(self.render_svg(node_id, cx)),
            _ => {}
        }

        let disabled = self.is_disabled(node_id);
        let is_focused = self.focused_node_id == Some(node_id) && !disabled;
        let resolved = self.dom.resolve_node_style(node_id, is_focused);
        let scroll_y = resolved.base.overflow_y == Some(Overflow::Scroll);
        let scroll_x = resolved.base.overflow_x == Some(Overflow::Scroll);

        let mut container = div().id(ElementId::Integer(node_id as u64));
        container = resolved.base.apply_to(container);

        if scroll_y || scroll_x {
            let handle = self.scroll_handles.entry(node_id).or_default().clone();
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
        let (has_click, children, has_down, has_up, has_hover) = match self.dom.get(node_id) {
            Some(node) => match &node.kind {
                NodeKind::Element(el) => (
                    el.events.contains_key(&EVENT_CLICK),
                    el.children.clone(),
                    el.events.contains_key(&EVENT_MOUSEDOWN),
                    el.events.contains_key(&EVENT_MOUSEUP),
                    el.events.contains_key(&EVENT_MOUSEENTER)
                        || el.events.contains_key(&EVENT_MOUSELEAVE),
                ),
                _ => (false, Vec::new(), false, false, false),
            },
            None => return None,
        };
        let has_click = has_click && !disabled;

        container = attach_interaction(
            container,
            node_id,
            focusable,
            disabled,
            has_down,
            has_up,
            has_hover,
            has_click,
            cx,
        );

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
        let disabled = self.is_disabled(node_id);
        let is_focused = self.focused_node_id == Some(node_id) && !disabled;
        if is_focused {
            self.ensure_text_input_state(node_id);
        }
        let resolved = self.dom.resolve_node_style(node_id, is_focused);
        let (value, placeholder, has_click, has_down, has_up, has_hover) =
            match self.dom.get(node_id) {
                Some(node) => match &node.kind {
                    NodeKind::Element(el) => (
                        el.attrs.get("value").cloned().unwrap_or_default(),
                        el.attrs.get("placeholder").cloned().unwrap_or_default(),
                        el.events.contains_key(&EVENT_CLICK),
                        el.events.contains_key(&EVENT_MOUSEDOWN),
                        el.events.contains_key(&EVENT_MOUSEUP),
                        el.events.contains_key(&EVENT_MOUSEENTER)
                            || el.events.contains_key(&EVENT_MOUSELEAVE),
                    ),
                    _ => (String::new(), String::new(), false, false, false, false),
                },
                None => return div().into_any_element(),
            };

        let mut input_el = div().id(ElementId::Integer(node_id as u64));
        input_el = resolved.base.apply_to(input_el);
        if !resolved.hover.is_empty() {
            let hover_block = resolved.hover;
            input_el = input_el.hover(move |s| hover_block.apply_to(s));
        }
        let focusable = self.dom.is_focusable(node_id);
        input_el = attach_interaction(
            input_el,
            node_id,
            focusable,
            disabled,
            has_down,
            has_up,
            has_hover,
            has_click && !disabled,
            cx,
        );

        let mut row = div().flex().items_center().whitespace_nowrap();
        if value.is_empty() {
            if is_focused {
                row = row.children(render_text_line("", 0, 0, None, true));
            }
            if !placeholder.is_empty() {
                row = row.child(
                    div()
                        .text_color(rgb(0x6c7086))
                        .child(placeholder),
                );
            } else if !is_focused {
                row = row.child(" ");
            }
        } else if is_focused {
            let state = self
                .text_inputs
                .get(&node_id)
                .cloned()
                .unwrap_or_else(|| TextInputState::at_end(&value));
            let selection = state.selection_range(&value);
            row = row.children(render_text_line(
                &value,
                0,
                state.cursor,
                selection,
                true,
            ));
        } else {
            row = row.child(value);
        }
        input_el = input_el.child(row);
        input_el.into_any_element()
    }

    fn render_textarea(&mut self, node_id: u32, cx: &Context<Self>) -> AnyElement {
        let disabled = self.is_disabled(node_id);
        let is_focused = self.focused_node_id == Some(node_id) && !disabled;
        if is_focused {
            self.ensure_text_input_state(node_id);
        }
        let resolved = self.dom.resolve_node_style(node_id, is_focused);
        let (value, placeholder, has_click, has_down, has_up, has_hover) =
            match self.dom.get(node_id) {
                Some(node) => match &node.kind {
                    NodeKind::Element(el) => (
                        el.attrs.get("value").cloned().unwrap_or_default(),
                        el.attrs.get("placeholder").cloned().unwrap_or_default(),
                        el.events.contains_key(&EVENT_CLICK),
                        el.events.contains_key(&EVENT_MOUSEDOWN),
                        el.events.contains_key(&EVENT_MOUSEUP),
                        el.events.contains_key(&EVENT_MOUSEENTER)
                            || el.events.contains_key(&EVENT_MOUSELEAVE),
                    ),
                    _ => (String::new(), String::new(), false, false, false, false),
                },
                None => return div().into_any_element(),
            };
        let handle = self.scroll_handles.entry(node_id).or_default().clone();

        let mut ta = div().id(ElementId::Integer(node_id as u64));
        ta = resolved.base.apply_to(ta);
        if !resolved.hover.is_empty() {
            let hover_block = resolved.hover;
            ta = ta.hover(move |s| hover_block.apply_to(s));
        }
        ta = ta.overflow_y_scroll().track_scroll(&handle);
        let focusable = self.dom.is_focusable(node_id);
        ta = attach_interaction(
            ta,
            node_id,
            focusable,
            disabled,
            has_down,
            has_up,
            has_hover,
            has_click && !disabled,
            cx,
        );

        let state = self
            .text_inputs
            .get(&node_id)
            .cloned()
            .unwrap_or_else(|| TextInputState::at_end(&value));
        let selection = if is_focused {
            state.selection_range(&value)
        } else {
            None
        };

        let mut lines: Vec<AnyElement> = Vec::new();
        let mut line_start = 0usize;
        for line in value.split('\n') {
            let line_len = line.chars().count();
            let mut row = div().flex().items_center().whitespace_nowrap();
            row = row.children(render_text_line(
                line,
                line_start,
                state.cursor,
                selection,
                is_focused,
            ));
            lines.push(row.into_any_element());
            line_start += line_len + 1;
        }
        if value.is_empty() && !is_focused && !placeholder.is_empty() {
            lines.push(
                div()
                    .text_color(rgb(0x6c7086))
                    .child(placeholder)
                    .into_any_element(),
            );
        }
        ta = ta.children(lines);
        ta.into_any_element()
    }

    fn render_checkbox(&mut self, node_id: u32, cx: &Context<Self>) -> AnyElement {
        let tag = self.dom.tag_name(node_id).map(str::to_owned);
        let disabled = self.is_disabled(node_id);
        let is_focused = self.focused_node_id == Some(node_id) && !disabled;
        let resolved = self.dom.resolve_node_style(node_id, is_focused);
        let checked = self
            .dom
            .get_attr(node_id, "checked")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let (has_down, has_up, has_hover) = match self.dom.get(node_id) {
            Some(node) => match &node.kind {
                NodeKind::Element(el) => (
                    el.events.contains_key(&EVENT_MOUSEDOWN),
                    el.events.contains_key(&EVENT_MOUSEUP),
                    el.events.contains_key(&EVENT_MOUSEENTER)
                        || el.events.contains_key(&EVENT_MOUSELEAVE),
                ),
                _ => (false, false, false),
            },
            None => (false, false, false),
        };

        let mut box_el = div().id(ElementId::Integer(node_id as u64));
        let mut geometry = StyleBlock::default();
        geometry.display = Some(Display::Flex);
        geometry.align_items = Some(AlignItems::Center);
        geometry.justify_content = Some(JustifyContent::Center);
        if !disabled {
            geometry.cursor = Some(CursorStyle::PointingHand);
        }
        if tag.as_deref() == Some("input") {
            geometry.min_width = Some(px(0.0).into());
            geometry.min_height = Some(px(0.0).into());
            geometry.flex_grow = Some(0.0);
            geometry.flex_shrink = Some(0.0);
        }
        if resolved.base.width.is_none() {
            geometry.width = Some(Length::Definite(px(18.0).into()));
        }
        if resolved.base.height.is_none() {
            geometry.height = Some(Length::Definite(px(18.0).into()));
        }
        box_el = geometry.apply_to(box_el);
        box_el = resolved.base.apply_to(box_el);
        if checked && !disabled {
            box_el = box_el.bg(rgb(0x89b4fa));
        }

        if !resolved.hover.is_empty() {
            let hover_block = resolved.hover;
            box_el = box_el.hover(move |s| hover_block.apply_to(s));
        }
        let focusable = self.dom.is_focusable(node_id);
        box_el = attach_interaction(
            box_el,
            node_id,
            focusable,
            disabled,
            has_down,
            has_up,
            has_hover,
            false,
            cx,
        );

        if checked {
            let mut tick = div().child("✓");
            let mut tick_style = StyleBlock::default();
            tick_style.text_color = Some(rgb(0x11111b));
            tick = tick_style.apply_to(tick);
            box_el = box_el.child(tick);
        }

        if !disabled {
            let view = cx.entity().clone();
            box_el = box_el.on_click(move |_event, _window, cx| {
                let (change_cb, click_cb, payload, on_event, bridge) =
                    view.update(cx, |this, cx| {
                        let payload = this.toggle_checkbox_native(node_id);
                        let change_cb = this.dom.get_event_callback(node_id, EVENT_CHANGE);
                        let click_cb = this.dom.get_event_callback(node_id, EVENT_CLICK);
                        cx.notify();
                        (change_cb, click_cb, payload, this.on_event, this.bridge.clone())
                    });
                if let Some(cb) = click_cb {
                    invoke_event_and_drain(
                        &view,
                        &bridge,
                        on_event,
                        cb,
                        EVENT_CLICK,
                        "",
                        cx,
                    );
                }
                if let Some(cb) = change_cb {
                    invoke_event_and_drain(
                        &view,
                        &bridge,
                        on_event,
                        cb,
                        EVENT_CHANGE,
                        &payload,
                        cx,
                    );
                }
            });
        }

        box_el.into_any_element()
    }

    fn render_select(&mut self, node_id: u32, cx: &Context<Self>) -> AnyElement {
        let disabled = self.is_disabled(node_id);
        let is_focused = self.focused_node_id == Some(node_id) && !disabled;
        let resolved = self.dom.resolve_node_style(node_id, is_focused);
        let (has_down, has_up, has_hover) = match self.dom.get(node_id) {
            Some(node) => match &node.kind {
                NodeKind::Element(el) => (
                    el.events.contains_key(&EVENT_MOUSEDOWN),
                    el.events.contains_key(&EVENT_MOUSEUP),
                    el.events.contains_key(&EVENT_MOUSEENTER)
                        || el.events.contains_key(&EVENT_MOUSELEAVE),
                ),
                _ => (false, false, false),
            },
            None => (false, false, false),
        };
        let options = self.select_options(node_id);
        let current_value = self.dom.get_attr(node_id, "value").unwrap_or("").to_owned();
        let selected_idx = options
            .iter()
            .position(|o| o.value == current_value)
            .unwrap_or(0);
        let label = options
            .get(selected_idx)
            .map(|o| o.label.clone())
            .unwrap_or_default();

        let mut select_el = div().id(ElementId::Integer(node_id as u64));
        select_el = resolved.base.apply_to(select_el);
        if !resolved.hover.is_empty() {
            let hover_block = resolved.hover;
            select_el = select_el.hover(move |s| hover_block.apply_to(s));
        }
        let focusable = self.dom.is_focusable(node_id);
        select_el = attach_interaction(
            select_el,
            node_id,
            focusable,
            disabled,
            has_down,
            has_up,
            has_hover,
            false,
            cx,
        );
        select_el = select_el.child(div().child(label)).child("▾");

        if !disabled {
            let view = cx.entity().clone();
            select_el = select_el.on_click(move |_event, _window, cx| {
                let (click_cb, on_event, bridge) = view.update(cx, |this, cx| {
                    if this.open_select == Some(node_id) {
                        this.open_select = None;
                    } else {
                        let opts = this.select_options(node_id);
                        let current_val = this
                            .dom
                            .get_attr(node_id, "value")
                            .unwrap_or("")
                            .to_owned();
                        let idx = opts
                            .iter()
                            .position(|o| o.value == current_val)
                            .unwrap_or(0);
                        this.select_active_index = idx;
                        this.open_select = Some(node_id);
                    }
                    let click_cb = this.dom.get_event_callback(node_id, EVENT_CLICK);
                    cx.notify();
                    (click_cb, this.on_event, this.bridge.clone())
                });
                if let Some(cb) = click_cb {
                    invoke_event_and_drain(
                        &view,
                        &bridge,
                        on_event,
                        cb,
                        EVENT_CLICK,
                        "",
                        cx,
                    );
                }
            });
        }

        if self.open_select == Some(node_id) {
            let active = self.select_active_index;
            let dropdown_id = ElementId::NamedInteger("jui-select-dropdown".into(), node_id as u64);
            let mut rows: Vec<AnyElement> = Vec::with_capacity(options.len());
            for (idx, opt) in options.into_iter().enumerate() {
                let mut row_style = StyleBlock::default();
                row_style.display = Some(Display::Flex);
                row_style.align_items = Some(AlignItems::Center);
                row_style.padding_top = Some(px(6.0).into());
                row_style.padding_bottom = Some(px(6.0).into());
                row_style.padding_left = Some(px(10.0).into());
                row_style.padding_right = Some(px(10.0).into());
                row_style.cursor = Some(CursorStyle::PointingHand);
                if idx == active {
                    row_style.bg = Some(rgb(0x313244));
                }
                let mut row = row_style.apply_to(div().id(ElementId::NamedInteger(
                    "jui-select-option".into(),
                    ((node_id as u64) << 32) | idx as u64,
                )));
                row = row.child(div().child(opt.label.clone()));

                let view = cx.entity().clone();
                let select_id = node_id;
                let option_value = opt.value.clone();
                row = row.on_mouse_down(MouseButton::Left, move |_ev, _window, cx| {
                    let value_for_click = option_value.clone();
                    let (change_cb, on_event, bridge) = view.update(cx, |this, cx| {
                        cx.stop_propagation();
                        this.dom
                            .set_attr_direct(select_id, "value", value_for_click.clone());
                        this.open_select = None;
                        this.select_active_index = idx;
                        let cb = this.dom.get_event_callback(select_id, EVENT_CHANGE);
                        cx.notify();
                        (cb, this.on_event, this.bridge.clone())
                    });
                    if let Some(cb) = change_cb {
                        invoke_event_and_drain(
                            &view,
                            &bridge,
                            on_event,
                            cb,
                            EVENT_CHANGE,
                            &option_value,
                            cx,
                        );
                    }
                });
                rows.push(row.into_any_element());
            }

            let mut dd_style = StyleBlock::default();
            dd_style.display = Some(Display::Flex);
            dd_style.flex_direction = Some(FlexDirection::Column);
            dd_style.min_width = Some(px(160.0).into());
            dd_style.bg = Some(rgb(0x181825));
            dd_style.border_color = Some(rgb(0x45475a));
            dd_style.set_border_all(px(1.0).into());
            dd_style.border_radius = Some(px(6.0).into());
            dd_style.padding_top = Some(px(4.0).into());
            dd_style.padding_bottom = Some(px(4.0).into());
            let dropdown = dd_style.apply_to(div().id(dropdown_id).children(rows));
            let overlay = deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.0), px(4.0)))
                    .child(dropdown),
            )
            .with_priority(1);
            select_el = select_el.child(overlay);
        }

        select_el.into_any_element()
    }

    fn render_img(&mut self, node_id: u32, cx: &Context<Self>) -> AnyElement {
        let disabled = self.is_disabled(node_id);
        let is_focused = self.focused_node_id == Some(node_id) && !disabled;
        let resolved = self.dom.resolve_node_style(node_id, is_focused);
        let src = self
            .dom
            .get_attr(node_id, "src")
            .unwrap_or("")
            .to_owned();
        let _ = cx;
        if src.is_empty() {
            let mut placeholder = div().id(ElementId::Integer(node_id as u64));
            placeholder = resolved.base.apply_to(placeholder);
            return placeholder.into_any_element();
        }
        let path = crate::assets::resolve_asset_path(&src);
        let image = resolved.base.apply_to(gpui::img(path));
        image.into_any_element()
    }

    fn render_svg(&mut self, node_id: u32, cx: &Context<Self>) -> AnyElement {
        let disabled = self.is_disabled(node_id);
        let is_focused = self.focused_node_id == Some(node_id) && !disabled;
        let resolved = self.dom.resolve_node_style(node_id, is_focused);
        let src = self
            .dom
            .get_attr(node_id, "src")
            .unwrap_or("")
            .to_owned();
        let _ = cx;
        if src.is_empty() {
            let mut placeholder = div().id(ElementId::Integer(node_id as u64));
            placeholder = resolved.base.apply_to(placeholder);
            return placeholder.into_any_element();
        }
        let path = crate::assets::resolve_asset_path(&src);
        let path_str = path.to_string_lossy().into_owned();
        let color = resolved.base.text_color.unwrap_or(rgb(0xcdd6f4));
        let icon = gpui::svg().path(path_str).text_color(color);
        let icon = resolved.base.apply_to(icon);
        icon.into_any_element()
    }
}

fn attach_interaction(
    mut container: Stateful<Div>,
    node_id: u32,
    focusable: bool,
    disabled: bool,
    has_mousedown: bool,
    has_mouseup: bool,
    has_hover: bool,
    has_click: bool,
    cx: &Context<RootView>,
) -> Stateful<Div> {
    if focusable || has_mousedown {
        let view = cx.entity().clone();
        container = container.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            let (pending, down_cb, on_event, bridge) = view.update(cx, |this, cx| {
                let mut pending = Vec::new();
                if disabled {
                    cx.stop_propagation();
                } else if focusable {
                    cx.stop_propagation();
                    if this.focused_node_id != Some(node_id) {
                        this.set_focus_with_events(Some(node_id), &mut pending);
                        cx.notify();
                    }
                    this.focus_handle.focus(window, cx);
                }
                let down_cb = if disabled {
                    None
                } else {
                    this.dom.get_event_callback(node_id, EVENT_MOUSEDOWN)
                };
                (pending, down_cb, this.on_event, this.bridge.clone())
            });
            invoke_pending_events(&view, &bridge, on_event, pending, cx);
            if let Some(cb) = down_cb {
                invoke_event_and_drain(
                    &view,
                    &bridge,
                    on_event,
                    cb,
                    EVENT_MOUSEDOWN,
                    "",
                    cx,
                );
            }
        });
    }

    if has_mouseup && !disabled {
        let view = cx.entity().clone();
        container = container.on_mouse_up(MouseButton::Left, move |_event, _window, cx| {
            let (up_cb, on_event, bridge) = {
                let info = view.read(cx);
                (
                    info.dom.get_event_callback(node_id, EVENT_MOUSEUP),
                    info.on_event,
                    info.bridge.clone(),
                )
            };
            if let Some(cb) = up_cb {
                invoke_event_and_drain(
                    &view,
                    &bridge,
                    on_event,
                    cb,
                    EVENT_MOUSEUP,
                    "",
                    cx,
                );
            }
        });
    }

    if has_hover {
        let view = cx.entity().clone();
        container = container.on_hover(move |hovered, _window, cx| {
            let entered = *hovered;
            let (cb, event_type, on_event, bridge) = view.update(cx, |this, _cx| {
                let cb = if entered {
                    if this.hovered_nodes.insert(node_id) {
                        this.dom.get_event_callback(node_id, EVENT_MOUSEENTER)
                    } else {
                        None
                    }
                } else if this.hovered_nodes.remove(&node_id) {
                    this.dom.get_event_callback(node_id, EVENT_MOUSELEAVE)
                } else {
                    None
                };
                (
                    cb,
                    if entered {
                        EVENT_MOUSEENTER
                    } else {
                        EVENT_MOUSELEAVE
                    },
                    this.on_event,
                    this.bridge.clone(),
                )
            });
            if let Some(cb) = cb {
                invoke_event_and_drain(&view, &bridge, on_event, cb, event_type, "", cx);
            }
        });
    }

    if has_click {
        let view = cx.entity().clone();
        container = container.on_click(move |_event, _window, cx| {
            let (cb_id, on_event, bridge) = {
                let info = view.read(cx);
                (
                    info.dom.get_event_callback(node_id, EVENT_CLICK),
                    info.on_event,
                    info.bridge.clone(),
                )
            };
            if let Some(callback_id) = cb_id {
                invoke_event_and_drain(
                    &view,
                    &bridge,
                    on_event,
                    callback_id,
                    EVENT_CLICK,
                    "",
                    cx,
                );
            }
        });
    }

    container
}

fn caret_element() -> AnyElement {
    div()
        .w(px(1.5))
        .h(px(16.0))
        .bg(rgb(0x89b4fa))
        .into_any_element()
}

/// Renders one logical line with optional selection highlight and caret.
fn render_text_line(
    line: &str,
    line_start: usize,
    cursor: usize,
    selection: Option<(usize, usize)>,
    show_caret: bool,
) -> Vec<AnyElement> {
    let line_len = line.chars().count();
    let line_end = line_start + line_len;
    let mut breaks = vec![0usize, line_len];
    let caret_in_line = show_caret && cursor >= line_start && cursor <= line_end;
    if caret_in_line {
        breaks.push(cursor - line_start);
    }
    if let Some((sel_start, sel_end)) = selection {
        if sel_start < line_end && sel_end > line_start {
            breaks.push(sel_start.saturating_sub(line_start).min(line_len));
            breaks.push(sel_end.saturating_sub(line_start).min(line_len));
        }
    }
    breaks.sort_unstable();
    breaks.dedup();

    let mut children: Vec<AnyElement> = Vec::new();
    for (i, &start) in breaks.iter().enumerate() {
        if caret_in_line && cursor - line_start == start {
            children.push(caret_element());
        }
        if i + 1 >= breaks.len() {
            continue;
        }
        let end = breaks[i + 1];
        if end <= start {
            continue;
        }
        let text: String = line.chars().skip(start).take(end - start).collect();
        let abs_start = line_start + start;
        let abs_end = line_start + end;
        let selected = selection
            .map(|(s, e)| s <= abs_start && abs_end <= e)
            .unwrap_or(false);
        if selected {
            let mut band = div().child(text);
            let mut band_style = StyleBlock::default();
            band_style.bg = Some(rgb(0x45475a));
            band_style.text_color = Some(rgb(0xf5e0dc));
            band = band_style.apply_to(band);
            children.push(band.into_any_element());
        } else {
            children.push(text.into_any_element());
        }
    }
    children
}

fn printable_text_from_key(key: &str, key_char: Option<&str>, shift: bool) -> Option<String> {
    if let Some(ch) = key_char {
        if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
            return Some(ch.to_owned());
        }
    }
    if key == "space" {
        return Some(" ".to_owned());
    }
    if key.chars().count() == 1 && !key.chars().all(|c| c.is_control()) {
        if shift {
            return Some(key.to_uppercase());
        }
        return Some(key.to_owned());
    }
    None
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
                    this.open_select = None;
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
        cx.read_from_clipboard().and_then(|item| item.text())
    } else {
        None
    };

    // Perform state update while briefly holding `RootView`, then release BEFORE firing callbacks.
    let outcome = view.update(cx, |this, cx| {
        let mut pending = Vec::new();
        let key_dispatch_node = this.focused_node_id;
        let mut input_event = None;
        let mut change_event = None;
        let mut clipboard_write = None;

        let mut swallow_edit = false;

        // Global Tab / Shift+Tab focus cycling in DOM pre-order.
        if key_lower == "tab" && !ctrl && !alt && !meta {
            let next = this
                .dom
                .next_focusable_node(this.focused_node_id, shift);
            if next.is_some() {
                this.set_focus_with_events(next, &mut pending);
                cx.notify();
            }
            swallow_edit = true;
        } else if key_lower == "escape" {
            if this.open_select.is_some() {
                this.open_select = None;
                this.select_active_index = 0;
                cx.notify();
                swallow_edit = true;
            } else if this.focused_node_id.is_some() {
                this.set_focus_with_events(None, &mut pending);
                cx.notify();
                swallow_edit = true;
            }
        }

        if !swallow_edit {
            let mut handled_widget = false;

            // An open `<select>` dropdown consumes Up/Down/Enter.
            if let Some(select_id) = this.open_select {
                let opts = this.select_options(select_id);
                match key_lower.as_str() {
                    "down" => {
                        if !opts.is_empty() {
                            this.select_active_index =
                                (this.select_active_index + 1) % opts.len();
                            cx.notify();
                        }
                        handled_widget = true;
                    }
                    "up" => {
                        if !opts.is_empty() {
                            let len = opts.len();
                            this.select_active_index =
                                (this.select_active_index + len - 1) % len;
                            cx.notify();
                        }
                        handled_widget = true;
                    }
                    "enter" => {
                        if !opts.is_empty() {
                            let idx = this.select_active_index.min(opts.len() - 1);
                            let value = opts[idx].value.clone();
                            this.dom
                                .set_attr_direct(select_id, "value", value.clone());
                            this.open_select = None;
                            let cb = this.dom.get_event_callback(select_id, EVENT_CHANGE);
                            if let Some(cb) = cb {
                                change_event = Some((cb, value));
                            }
                            cx.notify();
                        } else {
                            this.open_select = None;
                            cx.notify();
                        }
                        handled_widget = true;
                    }
                    _ => {}
                }
            }

            if !handled_widget {
                if let Some(focused) = this.focused_node_id {
                    if !this.dom.contains(focused) {
                        this.focused_node_id = None;
                    } else if !this.is_disabled(focused) {
                        let tag = this
                            .dom
                            .tag_name(focused)
                            .unwrap_or("")
                            .to_owned();
                        let is_checkbox =
                            tag == "checkbox" || (tag == "input" && this.is_checkbox_node(focused));

                        if is_checkbox {
                            if key_lower == "space" && !ctrl && !meta && !alt {
                                let payload = this.toggle_checkbox_native(focused);
                                let cb = this.dom.get_event_callback(focused, EVENT_CHANGE);
                                if let Some(cb) = cb {
                                    change_event = Some((cb, payload));
                                }
                                cx.notify();
                            }
                        } else if tag == "select" {
                            if (key_lower == "enter" || key_lower == "space")
                                && !ctrl
                                && !meta
                                && !alt
                            {
                                let opts = this.select_options(focused);
                                let current_val = this
                                    .dom
                                    .get_attr(focused, "value")
                                    .unwrap_or("")
                                    .to_owned();
                                let idx = opts
                                    .iter()
                                    .position(|o| o.value == current_val)
                                    .unwrap_or(0);
                                this.select_active_index = idx;
                                this.open_select = Some(focused);
                                cx.notify();
                            }
                        } else if tag == "input" || tag == "textarea" {
                            this.ensure_text_input_state(focused);
                            let is_textarea = tag == "textarea";
                            let mut value = this
                                .dom
                                .get_attr(focused, "value")
                                .unwrap_or("")
                                .to_owned();
                            let mut state = this
                                .text_inputs
                                .get(&focused)
                                .cloned()
                                .unwrap_or_else(|| TextInputState::at_end(&value));
                            let old_state = state.clone();
                            let mut text_changed = false;

                            if (ctrl || meta)
                                && !alt
                                && matches!(key_lower.as_str(), "a" | "c" | "x" | "v")
                            {
                                match key_lower.as_str() {
                                    "a" => {
                                        state.select_all(&value);
                                    }
                                    "c" => {
                                        clipboard_write = state.copy_selection(&value);
                                    }
                                    "x" => {
                                        if let Some(cut) = state.cut_selection(&mut value) {
                                            clipboard_write = Some(cut);
                                            text_changed = true;
                                        }
                                    }
                                    "v" => {
                                        if let Some(raw) = pasted_text.as_deref() {
                                            let paste = if is_textarea {
                                                raw.replace("\r\n", "\n").replace('\r', "\n")
                                            } else {
                                                raw.replace(['\r', '\n'], " ")
                                            };
                                            if state.insert(&mut value, &paste) {
                                                text_changed = true;
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            } else if key_lower == "left" {
                                state.move_left(&value, shift, ctrl || alt);
                            } else if key_lower == "right" {
                                state.move_right(&value, shift, ctrl || alt);
                            } else if key_lower == "home" {
                                state.move_home(&value, shift);
                            } else if key_lower == "end" {
                                state.move_end(&value, shift);
                            } else if key_lower == "up" && is_textarea {
                                state.move_up(&value, shift);
                            } else if key_lower == "down" && is_textarea {
                                state.move_down(&value, shift);
                            } else if key_lower == "backspace" {
                                if state.backspace(&mut value) {
                                    text_changed = true;
                                }
                            } else if key_lower == "delete" {
                                if state.delete(&mut value) {
                                    text_changed = true;
                                }
                            } else if key_lower == "enter" && is_textarea {
                                if state.insert(&mut value, "\n") {
                                    text_changed = true;
                                }
                            } else if key_lower == "enter"
                                || key_lower == "tab"
                                || key_lower == "escape"
                            {
                                // Ignore for text editing; KEYDOWN still dispatches below.
                            } else if !ctrl && !meta && !alt {
                                if let Some(text) = printable_text_from_key(
                                    &key,
                                    key_char.as_deref(),
                                    shift,
                                ) {
                                    if state.insert(&mut value, &text) {
                                        text_changed = true;
                                    }
                                }
                            }

                            if text_changed {
                                this.dom
                                    .set_attr_direct(focused, "value", value.clone());
                                let cb = this.dom.get_event_callback(focused, EVENT_INPUT);
                                if let Some(cb) = cb {
                                    input_event = Some((cb, value.clone()));
                                }
                                cx.notify();
                            } else if state != old_state {
                                cx.notify();
                            }
                            this.text_inputs.insert(focused, state);
                        }
                    }
                }
            }
        }

        let keydown_cb = this
            .dom
            .find_key_event_callback(key_dispatch_node, EVENT_KEYDOWN);
        let on_event = this.on_event;
        let bridge = this.bridge.clone();
        KeyOutcome {
            pending,
            input_event,
            change_event,
            clipboard_write,
            keydown_cb,
            on_event,
            bridge,
        }
    });

    // `RootView` borrow is completely released here!
    if let Some(text) = outcome.clipboard_write {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
    invoke_pending_events(
        view,
        &outcome.bridge,
        outcome.on_event,
        outcome.pending,
        cx,
    );
    if let Some((cb_id, value)) = outcome.input_event {
        invoke_event_and_drain(
            view,
            &outcome.bridge,
            outcome.on_event,
            cb_id,
            EVENT_INPUT,
            &value,
            cx,
        );
    }
    if let Some((cb_id, value)) = outcome.change_event {
        invoke_event_and_drain(
            view,
            &outcome.bridge,
            outcome.on_event,
            cb_id,
            EVENT_CHANGE,
            &value,
            cx,
        );
    }
    if let Some(cb_id) = outcome.keydown_cb {
        invoke_event_and_drain(
            view,
            &outcome.bridge,
            outcome.on_event,
            cb_id,
            EVENT_KEYDOWN,
            &payload,
            cx,
        );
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

    #[test]
    fn renders_text_line_splits_selection_and_caret() {
        let parts = render_text_line("hello", 0, 5, Some((1, 3)), true);
        // "h", selected "el", "lo", caret at end => 4 children
        assert_eq!(parts.len(), 4);
        let no_sel = render_text_line("hello", 0, 2, None, true);
        // "he", caret, "llo"
        assert_eq!(no_sel.len(), 3);
    }

    #[test]
    fn printable_key_helper_handles_chars_space_and_shift() {
        assert_eq!(
            printable_text_from_key("a", Some("a"), false).as_deref(),
            Some("a")
        );
        assert_eq!(
            printable_text_from_key("space", None, false).as_deref(),
            Some(" ")
        );
        assert_eq!(
            printable_text_from_key("a", None, true).as_deref(),
            Some("A")
        );
        assert_eq!(printable_text_from_key("left", None, false), None);
        assert_eq!(printable_text_from_key("enter", None, false), None);
    }
}
