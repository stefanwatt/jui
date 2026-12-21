//! Retained DOM arena indexed by client-assigned `u32` node IDs.
//!
//! Node ID `0` is reserved for the virtual document root whose children hold
//! the top-level mounted component elements.

use std::collections::HashMap;

use crate::protocol::Command;
use crate::style::{CssRule, ResolvedStyle};

/// Virtual root node ID reserved by SPEC.md.
pub const ROOT_NODE_ID: u32 = 0;

/// Element node payload.
#[derive(Debug, Clone)]
pub struct ElementData {
    pub tag: String,
    pub classes: Vec<String>,
    pub attrs: HashMap<String, String>,
    pub events: HashMap<u8, u32>,
    pub children: Vec<u32>,
    /// Set whenever classes, `style`, `disabled`, or other style-affecting attrs change.
    pub style_dirty: bool,
}

/// Kind of DOM node stored in [`DomArena`].
#[derive(Debug, Clone)]
pub enum NodeKind {
    Element(ElementData),
    Text(String),
    Anchor,
}

/// A retained DOM node.
#[derive(Debug, Clone)]
pub struct DomNode {
    pub id: u32,
    pub parent: Option<u32>,
    pub kind: NodeKind,
}

/// Cached resolved style for a single DOM node.
#[derive(Debug, Clone)]
struct CachedResolvedStyle {
    resolved: ResolvedStyle,
    css_rules_version: u64,
    is_focused: bool,
    is_disabled: bool,
}

/// Retained DOM tree + registered CSS rules.
#[derive(Debug)]
pub struct DomArena {
    nodes: HashMap<u32, DomNode>,
    css_rules: Vec<CssRule>,
    css_rules_version: u64,
    style_cache: HashMap<u32, CachedResolvedStyle>,
    style_resolve_count: u64,
}

impl Default for DomArena {
    fn default() -> Self {
        Self::new()
    }
}

impl DomArena {
    pub fn new() -> Self {
        let mut nodes = HashMap::new();
        nodes.insert(
            ROOT_NODE_ID,
            DomNode {
                id: ROOT_NODE_ID,
                parent: None,
                kind: NodeKind::Element(ElementData {
                    tag: "root".to_owned(),
                    classes: Vec::new(),
                    attrs: HashMap::new(),
                    events: HashMap::new(),
                    children: Vec::new(),
                    style_dirty: true,
                }),
            },
        );
        Self {
            nodes,
            css_rules: Vec::new(),
            css_rules_version: 0,
            style_cache: HashMap::new(),
            style_resolve_count: 0,
        }
    }

    pub fn get(&self, id: u32) -> Option<&DomNode> {
        self.nodes.get(&id)
    }

    pub fn contains(&self, id: u32) -> bool {
        self.nodes.contains_key(&id)
    }

    pub fn root_children(&self) -> &[u32] {
        match self.nodes.get(&ROOT_NODE_ID) {
            Some(DomNode {
                kind: NodeKind::Element(el),
                ..
            }) => &el.children,
            _ => &[],
        }
    }

    pub fn css_rules(&self) -> &[CssRule] {
        &self.css_rules
    }

    /// Monotonic version bumped whenever the registered CSS rule set changes.
    pub fn css_rules_version(&self) -> u64 {
        self.css_rules_version
    }

    /// Number of times `resolve_element_style` has actually been invoked through the cache.
    pub fn style_resolve_count(&self) -> u64 {
        self.style_resolve_count
    }

    /// Returns `true` if the node is an element carrying a truthy `disabled` attribute
    /// (present and not `"false"`).
    pub fn is_disabled(&self, node_id: u32) -> bool {
        matches!(
            self.nodes.get(&node_id).map(|n| &n.kind),
            Some(NodeKind::Element(el))
                if el.attrs.get("disabled").is_some_and(|v| !v.eq_ignore_ascii_case("false"))
        )
    }

    /// Returns `true` if the node exists, is focusable and not disabled.
    pub fn is_focusable(&self, node_id: u32) -> bool {
        if node_id == ROOT_NODE_ID {
            return false;
        }
        let Some(DomNode {
            kind: NodeKind::Element(el),
            ..
        }) = self.nodes.get(&node_id)
        else {
            return false;
        };
        if el.attrs.get("disabled").is_some_and(|v| !v.eq_ignore_ascii_case("false")) {
            return false;
        }
        if matches!(
            el.tag.as_str(),
            "input" | "textarea" | "button" | "select" | "checkbox"
        ) {
            return true;
        }
        if let Some(raw) = el.attrs.get("tabindex") {
            if let Ok(n) = raw.trim().parse::<i32>() {
                return n >= 0;
            }
        }
        false
    }

    /// Returns every focusable element ID in DOM tree pre-order.
    pub fn focusable_nodes(&self) -> Vec<u32> {
        let mut out = Vec::new();
        self.collect_focusable_nodes(ROOT_NODE_ID, &mut out);
        out
    }

    fn collect_focusable_nodes(&self, node_id: u32, out: &mut Vec<u32>) {
        let Some(DomNode {
            kind: NodeKind::Element(el),
            ..
        }) = self.nodes.get(&node_id)
        else {
            return;
        };
        for &child_id in &el.children {
            if self.is_focusable(child_id) {
                out.push(child_id);
            }
            self.collect_focusable_nodes(child_id, out);
        }
    }

    /// Cycles focus in DOM tree pre-order. Forward from `None` selects the first
    /// focusable node, backward from `None` selects the last.
    pub fn next_focusable_node(&self, current: Option<u32>, backwards: bool) -> Option<u32> {
        let focusable = self.focusable_nodes();
        if focusable.is_empty() {
            return None;
        }
        if let Some(cur) = current {
            if let Some(idx) = focusable.iter().position(|&id| id == cur) {
                let next = if backwards {
                    (idx + focusable.len() - 1) % focusable.len()
                } else {
                    (idx + 1) % focusable.len()
                };
                return Some(focusable[next]);
            }
        }
        if backwards {
            focusable.last().copied()
        } else {
            focusable.first().copied()
        }
    }

    /// Finds a keyboard event callback starting at the focused node and bubbling to the
    /// virtual root. When nothing is focused, checks the virtual root and its direct
    /// non-disabled root wrapper child(ren) so global shortcuts work without hijacking
    /// keystrokes into unfocused nested controls.
    pub fn find_key_event_callback(&self, focused: Option<u32>, event_type: u8) -> Option<u32> {
        if let Some(id) = focused {
            if self.contains(id) {
                return self.find_event_callback_bubbling(id, event_type);
            }
        }
        if let Some(cb) = self.find_event_callback_bubbling(ROOT_NODE_ID, event_type) {
            return Some(cb);
        }
        for &child_id in self.root_children() {
            if self.is_disabled(child_id) {
                continue;
            }
            if let Some(cb) = self.get_event_callback(child_id, event_type) {
                return Some(cb);
            }
        }
        None
    }

    /// Resolves and caches an element's style, recomputing only when the CSS rule
    /// version, focus state or the element's style-dirty flag has changed.
    pub fn resolve_node_style(&mut self, node_id: u32, is_focused: bool) -> ResolvedStyle {
        let (tag, classes, inline_style, dirty, is_disabled) = match self.nodes.get(&node_id) {
            Some(DomNode {
                kind: NodeKind::Element(el),
                ..
            }) => (
                el.tag.clone(),
                el.classes.clone(),
                el.attrs.get("style").cloned(),
                el.style_dirty,
                el.attrs
                    .get("disabled")
                    .is_some_and(|v| !v.eq_ignore_ascii_case("false")),
            ),
            _ => return ResolvedStyle::default(),
        };

        let version = self.css_rules_version;
        if !dirty {
            if let Some(entry) = self.style_cache.get(&node_id) {
                if entry.css_rules_version == version
                    && entry.is_focused == is_focused
                    && entry.is_disabled == is_disabled
                {
                    return entry.resolved.clone();
                }
            }
        }

        let resolved = crate::style::resolve_element_style_with_state(
            &tag,
            &classes,
            inline_style.as_deref(),
            &self.css_rules,
            is_focused,
            is_disabled,
        );
        self.style_resolve_count += 1;
        if let Some(DomNode {
            kind: NodeKind::Element(el),
            ..
        }) = self.nodes.get_mut(&node_id)
        {
            el.style_dirty = false;
        }
        self.style_cache.insert(
            node_id,
            CachedResolvedStyle {
                resolved: resolved.clone(),
                css_rules_version: version,
                is_focused,
                is_disabled,
            },
        );
        resolved
    }

    /// Returns the concatenated text content of a node subtree.
    pub fn text_content(&self, node_id: u32) -> String {
        let mut out = String::new();
        self.collect_text_content(node_id, &mut out);
        out
    }

    fn collect_text_content(&self, node_id: u32, out: &mut String) {
        match self.nodes.get(&node_id).map(|n| &n.kind) {
            Some(NodeKind::Text(text)) => out.push_str(text),
            Some(NodeKind::Element(el)) => {
                for &child in &el.children {
                    self.collect_text_content(child, out);
                }
            }
            Some(NodeKind::Anchor) | None => {}
        }
    }

    /// Returns the element's tag name, if the node exists and is an element.
    pub fn tag_name(&self, node_id: u32) -> Option<&str> {
        match &self.nodes.get(&node_id)?.kind {
            NodeKind::Element(el) => Some(el.tag.as_str()),
            _ => None,
        }
    }

    pub fn get_event_callback(&self, node_id: u32, event_type: u8) -> Option<u32> {
        match self.nodes.get(&node_id) {
            Some(DomNode {
                kind: NodeKind::Element(el),
                ..
            }) => el.events.get(&event_type).copied(),
            _ => None,
        }
    }

    /// Walks up from `node_id` (inclusive) to find the first registered callback for `event_type`.
    pub fn find_event_callback_bubbling(&self, mut node_id: u32, event_type: u8) -> Option<u32> {
        loop {
            let node = self.nodes.get(&node_id)?;
            if let NodeKind::Element(el) = &node.kind {
                if let Some(&cb) = el.events.get(&event_type) {
                    return Some(cb);
                }
            }
            match node.parent {
                Some(p) => node_id = p,
                None => return None,
            }
        }
    }

    /// Gets the current `value` attribute of an input node (or empty string).
    pub fn get_attr(&self, node_id: u32, key: &str) -> Option<&str> {
        match self.nodes.get(&node_id) {
            Some(DomNode {
                kind: NodeKind::Element(el),
                ..
            }) => el.attrs.get(key).map(String::as_str),
            _ => None,
        }
    }

    /// Mutates an attribute directly (used when `<input>` processes user keystrokes).
    pub fn set_attr_direct(&mut self, node_id: u32, key: &str, value: String) {
        let key_lower = key.to_ascii_lowercase();
        let affects_style = key_lower == "style" || key_lower == "disabled";
        if let Some(DomNode {
            kind: NodeKind::Element(el),
            ..
        }) = self.nodes.get_mut(&node_id)
        {
            el.attrs.insert(key_lower, value);
            if affects_style {
                el.style_dirty = true;
            }
        }
    }

    /// Removes an attribute (case-insensitive key, matching `SET_ATTR` lowercasing).
    pub fn remove_attr(&mut self, node_id: u32, key: &str) {
        if let Some(DomNode {
            kind: NodeKind::Element(el),
            ..
        }) = self.nodes.get_mut(&node_id)
        {
            el.attrs.remove(&key.to_ascii_lowercase());
            el.style_dirty = true;
        }
        self.style_cache.remove(&node_id);
    }

    /// Removes every child subtree of `parent_id` in one operation.
    pub fn clear_children(&mut self, parent_id: u32) {
        let children = match self.nodes.get_mut(&parent_id) {
            Some(DomNode {
                kind: NodeKind::Element(el),
                ..
            }) => std::mem::take(&mut el.children),
            _ => return,
        };
        for child_id in children {
            if let Some(child) = self.nodes.get_mut(&child_id) {
                child.parent = None;
            }
            self.remove_subtree(child_id);
        }
    }

    /// Clears all registered CSS rules (used by hot reload).
    pub fn clear_css_rules(&mut self) {
        self.css_rules_version = self.css_rules_version.wrapping_add(1);
        self.css_rules.clear();
        self.style_cache.clear();
    }

    /// Applies a single decoded [`Command`] to the arena.
    pub fn apply_command(&mut self, cmd: Command) {
        match cmd {
            Command::CreateElement { node_id, tag } => {
                if node_id == ROOT_NODE_ID {
                    return;
                }
                self.style_cache.remove(&node_id);
                self.nodes.insert(
                    node_id,
                    DomNode {
                        id: node_id,
                        parent: None,
                        kind: NodeKind::Element(ElementData {
                            tag: tag.to_ascii_lowercase(),
                            classes: Vec::new(),
                            attrs: HashMap::new(),
                            events: HashMap::new(),
                            children: Vec::new(),
                            style_dirty: true,
                        }),
                    },
                );
            }
            Command::CreateText { node_id, text } => {
                if node_id == ROOT_NODE_ID {
                    return;
                }
                self.style_cache.remove(&node_id);
                self.nodes.insert(
                    node_id,
                    DomNode {
                        id: node_id,
                        parent: None,
                        kind: NodeKind::Text(text),
                    },
                );
            }
            Command::RemoveNode { node_id } => {
                if node_id == ROOT_NODE_ID {
                    return;
                }
                self.detach_from_parent(node_id);
                self.remove_subtree(node_id);
            }
            Command::AppendChild {
                parent_id,
                child_id,
            } => {
                if child_id == ROOT_NODE_ID || parent_id == child_id {
                    return;
                }
                if !self.nodes.contains_key(&parent_id) || !self.nodes.contains_key(&child_id) {
                    return;
                }
                self.detach_from_parent(child_id);
                if let Some(DomNode {
                    kind: NodeKind::Element(parent),
                    ..
                }) = self.nodes.get_mut(&parent_id)
                {
                    parent.children.push(child_id);
                }
                if let Some(child) = self.nodes.get_mut(&child_id) {
                    child.parent = Some(parent_id);
                }
            }
            Command::InsertBefore {
                parent_id,
                child_id,
                anchor_id,
            } => {
                if child_id == ROOT_NODE_ID || parent_id == child_id || child_id == anchor_id {
                    return;
                }
                if !self.nodes.contains_key(&parent_id) || !self.nodes.contains_key(&child_id) {
                    return;
                }
                self.detach_from_parent(child_id);
                if let Some(DomNode {
                    kind: NodeKind::Element(parent),
                    ..
                }) = self.nodes.get_mut(&parent_id)
                {
                    if anchor_id == 0 {
                        parent.children.push(child_id);
                    } else if let Some(pos) = parent.children.iter().position(|&id| id == anchor_id)
                    {
                        parent.children.insert(pos, child_id);
                    } else {
                        parent.children.push(child_id);
                    }
                }
                if let Some(child) = self.nodes.get_mut(&child_id) {
                    child.parent = Some(parent_id);
                }
            }
            Command::SetText { node_id, text } => {
                if let Some(DomNode {
                    kind: NodeKind::Text(t),
                    ..
                }) = self.nodes.get_mut(&node_id)
                {
                    *t = text;
                }
            }
            Command::SetClass { node_id, class } => {
                if let Some(DomNode {
                    kind: NodeKind::Element(el),
                    ..
                }) = self.nodes.get_mut(&node_id)
                {
                    el.classes = class.split_whitespace().map(str::to_owned).collect();
                    el.style_dirty = true;
                }
            }
            Command::SetAttr {
                node_id,
                key,
                value,
            } => {
                let key_lower = key.to_ascii_lowercase();
                let affects_style = key_lower == "style" || key_lower == "disabled";
                if let Some(DomNode {
                    kind: NodeKind::Element(el),
                    ..
                }) = self.nodes.get_mut(&node_id)
                {
                    el.attrs.insert(key_lower, value);
                    if affects_style {
                        el.style_dirty = true;
                    }
                }
            }
            Command::RegisterEvent {
                node_id,
                event_type,
                callback_id,
            } => {
                if let Some(DomNode {
                    kind: NodeKind::Element(el),
                    ..
                }) = self.nodes.get_mut(&node_id)
                {
                    el.events.insert(event_type, callback_id);
                }
            }
            Command::UnregisterEvent {
                node_id,
                event_type,
            } => {
                if let Some(DomNode {
                    kind: NodeKind::Element(el),
                    ..
                }) = self.nodes.get_mut(&node_id)
                {
                    el.events.remove(&event_type);
                }
            }
            Command::RegisterCssRule { selector, props } => {
                self.css_rules_version = self.css_rules_version.wrapping_add(1);
                let rule = CssRule::parse(&selector, &props);
                if !rule.selectors.is_empty() && !rule.declarations.is_empty() {
                    // Replace existing rule with the same selector in place (supports live CSS hot reload).
                    if let Some(existing) = self
                        .css_rules
                        .iter_mut()
                        .find(|r| r.raw_selector == rule.raw_selector)
                    {
                        *existing = rule;
                    } else {
                        self.css_rules.push(rule);
                    }
                }
            }
            Command::CreateAnchor { node_id } => {
                if node_id == ROOT_NODE_ID {
                    return;
                }
                self.style_cache.remove(&node_id);
                self.nodes.insert(
                    node_id,
                    DomNode {
                        id: node_id,
                        parent: None,
                        kind: NodeKind::Anchor,
                    },
                );
            }
            Command::RemoveAttr { node_id, key } => {
                self.remove_attr(node_id, &key);
            }
            Command::ClearChildren { parent_id } => {
                self.clear_children(parent_id);
            }
            Command::ClearCssRules => {
                self.clear_css_rules();
            }
        }
    }

    fn detach_from_parent(&mut self, child_id: u32) {
        let old_parent = self.nodes.get_mut(&child_id).and_then(|n| n.parent.take());
        if let Some(parent_id) = old_parent {
            if let Some(DomNode {
                kind: NodeKind::Element(parent),
                ..
            }) = self.nodes.get_mut(&parent_id)
            {
                parent.children.retain(|&id| id != child_id);
            }
        }
    }

    fn remove_subtree(&mut self, node_id: u32) {
        let mut stack = vec![node_id];
        while let Some(id) = stack.pop() {
            self.style_cache.remove(&id);
            if let Some(node) = self.nodes.remove(&id) {
                if let NodeKind::Element(el) = node.kind {
                    stack.extend(el.children);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::EVENT_CLICK;

    #[test]
    fn append_insert_before_and_remove_node_tree_ops() {
        let mut arena = DomArena::new();

        // Create container + anchor + 3 items
        arena.apply_command(Command::CreateElement {
            node_id: 1,
            tag: "div".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 0,
            child_id: 1,
        });

        arena.apply_command(Command::CreateText {
            node_id: 2,
            text: "".into(),
        }); // anchor
        arena.apply_command(Command::AppendChild {
            parent_id: 1,
            child_id: 2,
        });

        arena.apply_command(Command::CreateElement {
            node_id: 3,
            tag: "p".into(),
        });
        arena.apply_command(Command::CreateText {
            node_id: 4,
            text: "first".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 3,
            child_id: 4,
        });

        // Insert node 3 before anchor 2
        arena.apply_command(Command::InsertBefore {
            parent_id: 1,
            child_id: 3,
            anchor_id: 2,
        });

        // Insert node 5 with anchor_id == 0 (append at end)
        arena.apply_command(Command::CreateElement {
            node_id: 5,
            tag: "span".into(),
        });
        arena.apply_command(Command::InsertBefore {
            parent_id: 1,
            child_id: 5,
            anchor_id: 0,
        });

        let children = match &arena.get(1).unwrap().kind {
            NodeKind::Element(e) => e.children.clone(),
            _ => panic!("expected element"),
        };
        assert_eq!(children, vec![3, 2, 5]);

        // Move node 5 before node 3 via InsertBefore
        arena.apply_command(Command::InsertBefore {
            parent_id: 1,
            child_id: 5,
            anchor_id: 3,
        });
        let children = match &arena.get(1).unwrap().kind {
            NodeKind::Element(e) => e.children.clone(),
            _ => panic!("expected element"),
        };
        assert_eq!(children, vec![5, 3, 2]);

        // Remove node 3 — must detach from parent AND recursively remove child 4
        arena.apply_command(Command::RemoveNode { node_id: 3 });
        assert!(!arena.contains(3));
        assert!(!arena.contains(4));
        let children = match &arena.get(1).unwrap().kind {
            NodeKind::Element(e) => e.children.clone(),
            _ => panic!("expected element"),
        };
        assert_eq!(children, vec![5, 2]);
    }

    #[test]
    fn events_classes_attrs_and_css_rules() {
        let mut arena = DomArena::new();
        arena.apply_command(Command::CreateElement {
            node_id: 10,
            tag: "BUTTON".into(),
        });
        arena.apply_command(Command::SetClass {
            node_id: 10,
            class: "  btn   btn-primary  jui-a1 ".into(),
        });
        arena.apply_command(Command::SetAttr {
            node_id: 10,
            key: "Style".into(),
            value: "color: #fff;".into(),
        });
        arena.apply_command(Command::RegisterEvent {
            node_id: 10,
            event_type: EVENT_CLICK,
            callback_id: 77,
        });
        arena.apply_command(Command::RegisterCssRule {
            selector: ".btn.jui-a1".into(),
            props: "padding: 8px 14px;".into(),
        });

        assert_eq!(arena.get_event_callback(10, EVENT_CLICK), Some(77));
        assert_eq!(arena.get_attr(10, "style"), Some("color: #fff;"));
        assert_eq!(arena.css_rules().len(), 1);

        arena.apply_command(Command::UnregisterEvent {
            node_id: 10,
            event_type: EVENT_CLICK,
        });
        assert_eq!(arena.get_event_callback(10, EVENT_CLICK), None);
    }

    #[test]
    fn anchor_remove_attr_clear_children_and_clear_css_rules() {
        let mut arena = DomArena::new();

        arena.apply_command(Command::CreateElement {
            node_id: 1,
            tag: "DIV".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 0,
            child_id: 1,
        });
        arena.apply_command(Command::SetAttr {
            node_id: 1,
            key: "Title".into(),
            value: "hello".into(),
        });
        arena.apply_command(Command::SetAttr {
            node_id: 1,
            key: "style".into(),
            value: "color: red;".into(),
        });
        assert_eq!(arena.get_attr(1, "title"), Some("hello"));

        // 0x0D REMOVE_ATTR removes case-insensitively and leaves other attrs intact.
        arena.apply_command(Command::RemoveAttr {
            node_id: 1,
            key: "STYLE".into(),
        });
        assert_eq!(arena.get_attr(1, "style"), None);
        assert_eq!(arena.get_attr(1, "title"), Some("hello"));
        // Removing a missing attr is a harmless no-op.
        arena.apply_command(Command::RemoveAttr {
            node_id: 1,
            key: "missing".into(),
        });

        // 0x0C CREATE_ANCHOR creates NodeKind::Anchor; root anchor id is ignored.
        arena.apply_command(Command::CreateAnchor { node_id: 2 });
        arena.apply_command(Command::AppendChild {
            parent_id: 1,
            child_id: 2,
        });
        assert!(matches!(
            arena.get(2).map(|n| &n.kind),
            Some(NodeKind::Anchor)
        ));
        arena.apply_command(Command::CreateAnchor { node_id: 0 });
        assert!(matches!(
            arena.get(0).map(|n| &n.kind),
            Some(NodeKind::Element(_))
        ));

        // Nested subtree to be cleared in one command.
        arena.apply_command(Command::CreateElement {
            node_id: 3,
            tag: "p".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 1,
            child_id: 3,
        });
        arena.apply_command(Command::CreateText {
            node_id: 4,
            text: "nested".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 3,
            child_id: 4,
        });
        arena.apply_command(Command::CreateElement {
            node_id: 5,
            tag: "span".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 1,
            child_id: 5,
        });

        // 0x0E CLEAR_CHILDREN removes all child subtrees, keeping parent alive.
        arena.apply_command(Command::ClearChildren { parent_id: 1 });
        assert!(arena.contains(1));
        assert!(!arena.contains(2));
        assert!(!arena.contains(3));
        assert!(!arena.contains(4));
        assert!(!arena.contains(5));
        let children = match &arena.get(1).unwrap().kind {
            NodeKind::Element(e) => e.children.clone(),
            _ => panic!("expected element"),
        };
        assert!(children.is_empty());
        // Clearing a missing/non-element parent is a no-op.
        arena.apply_command(Command::ClearChildren { parent_id: 999 });

        // 0x0F CLEAR_CSS_RULES clears all registered rules.
        arena.apply_command(Command::RegisterCssRule {
            selector: ".a".into(),
            props: "color: red;".into(),
        });
        arena.apply_command(Command::RegisterCssRule {
            selector: ".b".into(),
            props: "padding: 4px;".into(),
        });
        assert_eq!(arena.css_rules().len(), 2);
        arena.apply_command(Command::ClearCssRules);
        assert!(arena.css_rules().is_empty());
    }
    #[test]
    fn disabled_checkbox_and_select_dom_handling() {
        let mut arena = DomArena::new();
        arena.apply_command(Command::CreateElement {
            node_id: 1,
            tag: "button".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 0,
            child_id: 1,
        });
        arena.apply_command(Command::SetClass {
            node_id: 1,
            class: "btn".into(),
        });
        arena.apply_command(Command::RegisterCssRule {
            selector: ".btn:disabled".into(),
            props: "background-color: #445566;".into(),
        });
        arena.apply_command(Command::SetAttr {
            node_id: 1,
            key: "disabled".into(),
            value: "true".into(),
        });
        assert!(arena.is_disabled(1));
        assert!(!arena.is_focusable(1));
        let disabled_style = arena.resolve_node_style(1, false);
        assert_eq!(disabled_style.base.bg, Some(gpui::rgb(0x445566)));

        arena.apply_command(Command::RemoveAttr {
            node_id: 1,
            key: "disabled".into(),
        });
        assert!(!arena.is_disabled(1));
        assert!(arena.is_focusable(1));
        let enabled_style = arena.resolve_node_style(1, false);
        assert_ne!(enabled_style.base.bg, Some(gpui::rgb(0x445566)));

        // Checkbox alias is focusable, and select text_content collects option labels.
        arena.apply_command(Command::CreateElement {
            node_id: 2,
            tag: "checkbox".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 0,
            child_id: 2,
        });
        assert!(arena.is_focusable(2));

        arena.apply_command(Command::CreateElement {
            node_id: 3,
            tag: "select".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 0,
            child_id: 3,
        });
        arena.apply_command(Command::CreateElement {
            node_id: 4,
            tag: "option".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 3,
            child_id: 4,
        });
        arena.apply_command(Command::CreateText {
            node_id: 5,
            text: "Alpha".into(),
        });
        arena.apply_command(Command::AppendChild {
            parent_id: 4,
            child_id: 5,
        });
        assert_eq!(arena.text_content(3), "Alpha");
    }

    #[test]
    fn dom_arena_1000_item_reorder_and_benchmark() {
        use std::time::Instant;

        const N: u32 = 1000;
        const PARENT: u32 = 1;
        const ANCHOR: u32 = 2;
        const FIRST: u32 = 3;

        fn build_arena() -> DomArena {
            let mut arena = DomArena::new();
            arena.apply_command(Command::CreateElement {
                node_id: PARENT,
                tag: "ul".into(),
            });
            arena.apply_command(Command::AppendChild {
                parent_id: 0,
                child_id: PARENT,
            });
            arena.apply_command(Command::CreateAnchor { node_id: ANCHOR });
            arena.apply_command(Command::AppendChild {
                parent_id: PARENT,
                child_id: ANCHOR,
            });
            for i in 0..N {
                let id = FIRST + i;
                arena.apply_command(Command::CreateElement {
                    node_id: id,
                    tag: "li".into(),
                });
                arena.apply_command(Command::InsertBefore {
                    parent_id: PARENT,
                    child_id: id,
                    anchor_id: ANCHOR,
                });
            }
            arena
        }

        fn element_children(arena: &DomArena, parent: u32) -> Vec<u32> {
            match &arena.get(parent).expect("parent exists").kind {
                NodeKind::Element(el) => el.children.clone(),
                other => panic!("expected element, got {other:?}"),
            }
        }

        let mut arena = build_arena();
        assert_eq!(element_children(&arena, PARENT).len(), (N + 1) as usize);

        // The command sequence emitted by Java's shorter-block reverse heuristic:
        // move each node N-1 down to 1 immediately before the first node.
        let reverse_commands: Vec<Command> = (1..N)
            .rev()
            .map(|i| Command::InsertBefore {
                parent_id: PARENT,
                child_id: FIRST + i,
                anchor_id: FIRST,
            })
            .collect();
        assert_eq!(reverse_commands.len(), (N - 1) as usize);

        let reverse_start = Instant::now();
        for command in &reverse_commands {
            arena.apply_command(command.clone());
        }
        let reverse_elapsed = reverse_start.elapsed();

        let mut expected: Vec<u32> = (0..N).rev().map(|i| FIRST + i).collect();
        expected.push(ANCHOR);
        assert_eq!(
            element_children(&arena, PARENT),
            expected,
            "1,000-item reversal must match exact expected child order"
        );

        // Reverse back to the original order: insert 0..N-2 immediately before the old head.
        let restore_commands: Vec<Command> = (0..N - 1)
            .map(|i| Command::InsertBefore {
                parent_id: PARENT,
                child_id: FIRST + i,
                anchor_id: FIRST + N - 1,
            })
            .collect();
        let restore_start = Instant::now();
        for command in &restore_commands {
            arena.apply_command(command.clone());
        }
        let restore_elapsed = restore_start.elapsed();

        let mut original: Vec<u32> = (0..N).map(|i| FIRST + i).collect();
        original.push(ANCHOR);
        assert_eq!(
            element_children(&arena, PARENT),
            original,
            "second 1,000-item reorder must restore exact original child order"
        );

        println!(
            "[jui-gpui bench] DomArena 1000-item reorder ({} InsertBefore each): reverse={:?}, restore={:?}",
            N - 1,
            reverse_elapsed,
            restore_elapsed
        );
        // Guard against accidental quadratic blowups while keeping CI timing assertions generous.
        assert!(reverse_elapsed.as_secs_f64() < 5.0, "reverse reorder unexpectedly slow: {reverse_elapsed:?}");
        assert!(restore_elapsed.as_secs_f64() < 5.0, "restore reorder unexpectedly slow: {restore_elapsed:?}");
    }

    #[test]
    fn focusability_rules_and_preorder_tab_cycling() {
        let mut arena = DomArena::new();

        // <div> (non-focusable wrapper)
        //   <button>  (focusable)
        //   <div tabindex="-1">  (not focusable)
        //   <div tabindex="0">  (focusable)
        //     <input>  (focusable, nested after parent in pre-order)
        //   <textarea>  (focusable)
        //   <select disabled>  (disabled -> not focusable)
        //   <button disabled="true">  (disabled -> not focusable)
        //   <select>  (focusable)
        fn mk(arena: &mut DomArena, id: u32, tag: &str) {
            arena.apply_command(Command::CreateElement {
                node_id: id,
                tag: tag.into(),
            });
        }
        mk(&mut arena, 1, "div");
        arena.apply_command(Command::AppendChild { parent_id: 0, child_id: 1 });
        mk(&mut arena, 2, "button");
        arena.apply_command(Command::AppendChild { parent_id: 1, child_id: 2 });
        mk(&mut arena, 3, "div");
        arena.apply_command(Command::SetAttr { node_id: 3, key: "tabindex".into(), value: "-1".into() });
        arena.apply_command(Command::AppendChild { parent_id: 1, child_id: 3 });
        mk(&mut arena, 4, "div");
        arena.apply_command(Command::SetAttr { node_id: 4, key: "tabindex".into(), value: "0".into() });
        arena.apply_command(Command::AppendChild { parent_id: 1, child_id: 4 });
        mk(&mut arena, 5, "input");
        arena.apply_command(Command::AppendChild { parent_id: 4, child_id: 5 });
        mk(&mut arena, 6, "textarea");
        arena.apply_command(Command::AppendChild { parent_id: 1, child_id: 6 });
        mk(&mut arena, 7, "select");
        arena.apply_command(Command::SetAttr { node_id: 7, key: "disabled".into(), value: "true".into() });
        arena.apply_command(Command::AppendChild { parent_id: 1, child_id: 7 });
        mk(&mut arena, 8, "button");
        arena.apply_command(Command::SetAttr { node_id: 8, key: "disabled".into(), value: "".into() });
        arena.apply_command(Command::AppendChild { parent_id: 1, child_id: 8 });
        mk(&mut arena, 9, "select");
        arena.apply_command(Command::AppendChild { parent_id: 1, child_id: 9 });

        assert!(!arena.is_focusable(1));
        assert!(arena.is_focusable(2));
        assert!(!arena.is_focusable(3));
        assert!(arena.is_focusable(4));
        assert!(arena.is_focusable(5));
        assert!(arena.is_focusable(6));
        assert!(!arena.is_focusable(7));
        assert!(!arena.is_focusable(8));
        assert!(arena.is_focusable(9));

        // Pre-order: wrapper's focusable child 4 appears before its child 5.
        assert_eq!(arena.focusable_nodes(), vec![2, 4, 5, 6, 9]);

        // Forward cycle wraps at the end.
        assert_eq!(arena.next_focusable_node(None, false), Some(2));
        assert_eq!(arena.next_focusable_node(Some(2), false), Some(4));
        assert_eq!(arena.next_focusable_node(Some(9), false), Some(2));

        // Backward cycle selects last when unfocused and wraps at the start.
        assert_eq!(arena.next_focusable_node(None, true), Some(9));
        assert_eq!(arena.next_focusable_node(Some(2), true), Some(9));
        assert_eq!(arena.next_focusable_node(Some(5), true), Some(4));
    }

    #[test]
    fn keyboard_callbacks_bubble_from_focus_and_fall_back_globally() {
        let mut arena = DomArena::new();
        use crate::protocol::{EVENT_KEYDOWN, EVENT_KEYUP};

        // root wrapper 1 with global handler, child button 2 with own handler, input 3.
        arena.apply_command(Command::CreateElement { node_id: 1, tag: "div".into() });
        arena.apply_command(Command::AppendChild { parent_id: 0, child_id: 1 });
        arena.apply_command(Command::RegisterEvent { node_id: 1, event_type: EVENT_KEYDOWN, callback_id: 10 });
        arena.apply_command(Command::RegisterEvent { node_id: 1, event_type: EVENT_KEYUP, callback_id: 11 });
        arena.apply_command(Command::CreateElement { node_id: 2, tag: "button".into() });
        arena.apply_command(Command::AppendChild { parent_id: 1, child_id: 2 });
        arena.apply_command(Command::RegisterEvent { node_id: 2, event_type: EVENT_KEYDOWN, callback_id: 20 });
        arena.apply_command(Command::CreateElement { node_id: 3, tag: "input".into() });
        arena.apply_command(Command::AppendChild { parent_id: 1, child_id: 3 });

        // Focused button gets its own handler.
        assert_eq!(arena.find_key_event_callback(Some(2), EVENT_KEYDOWN), Some(20));
        // Focused input has no own keydown, bubbles to root wrapper.
        assert_eq!(arena.find_key_event_callback(Some(3), EVENT_KEYDOWN), Some(10));
        // Unfocused: root wrapper/document listener is still found.
        assert_eq!(arena.find_key_event_callback(None, EVENT_KEYDOWN), Some(10));
        assert_eq!(arena.find_key_event_callback(None, EVENT_KEYUP), Some(11));
        // Virtual root listener also works globally.
        arena.apply_command(Command::RegisterEvent { node_id: 0, event_type: EVENT_KEYUP, callback_id: 99 });
        assert_eq!(arena.find_key_event_callback(None, EVENT_KEYUP), Some(99));
    }

    #[test]
    fn style_cache_hits_and_invalidates_on_class_attr_focus_and_css_rule_changes() {
        let mut arena = DomArena::new();
        arena.apply_command(Command::CreateElement { node_id: 1, tag: "input".into() });
        arena.apply_command(Command::AppendChild { parent_id: 0, child_id: 1 });
        arena.apply_command(Command::SetClass { node_id: 1, class: "btn".into() });
        arena.apply_command(Command::RegisterCssRule {
            selector: ".btn".into(),
            props: "background-color: #111111;".into(),
        });
        let v1 = arena.css_rules_version();
        assert_eq!(v1, 1);

        // First resolution computes once; repeated calls hit the cache.
        let first = arena.resolve_node_style(1, false);
        assert_eq!(first.base.bg, Some(gpui::rgb(0x111111)));
        assert_eq!(arena.style_resolve_count(), 1);
        let second = arena.resolve_node_style(1, false);
        assert_eq!(second.base.bg, Some(gpui::rgb(0x111111)));
        assert_eq!(arena.style_resolve_count(), 1, "repeated render is a cache hit");

        // Focus change invalidates (even though classes/attrs/rules unchanged).
        let focused = arena.resolve_node_style(1, true);
        assert!(focused.base.border_color.is_some());
        assert_eq!(arena.style_resolve_count(), 2);
        // Switching back to unfocused recomputes too because cached focus state differs.
        let _ = arena.resolve_node_style(1, false);
        assert_eq!(arena.style_resolve_count(), 3);
        let _ = arena.resolve_node_style(1, false);
        assert_eq!(arena.style_resolve_count(), 3, "unfocused cache hit restored");

        // SetClass invalidates.
        arena.apply_command(Command::SetClass { node_id: 1, class: "btn active".into() });
        let _ = arena.resolve_node_style(1, false);
        assert_eq!(arena.style_resolve_count(), 4, "SetClass invalidates cache");
        let _ = arena.resolve_node_style(1, false);
        assert_eq!(arena.style_resolve_count(), 4);

        // SetAttr("style") invalidates and changes the resolved style.
        arena.apply_command(Command::SetAttr {
            node_id: 1,
            key: "style".into(),
            value: "color: #ff00aa;".into(),
        });
        let styled = arena.resolve_node_style(1, false);
        assert_eq!(styled.base.text_color, Some(gpui::rgb(0xff00aa)));
        assert_eq!(arena.style_resolve_count(), 5, "SetAttr(style) invalidates cache");

        // SetAttr("disabled") also invalidates.
        arena.apply_command(Command::SetAttr {
            node_id: 1,
            key: "disabled".into(),
            value: "true".into(),
        });
        let _ = arena.resolve_node_style(1, false);
        assert_eq!(arena.style_resolve_count(), 6, "SetAttr(disabled) invalidates cache");

        // RemoveAttr invalidates.
        arena.apply_command(Command::RemoveAttr {
            node_id: 1,
            key: "style".into(),
        });
        let _ = arena.resolve_node_style(1, false);
        assert_eq!(arena.style_resolve_count(), 7, "RemoveAttr invalidates cache");
        let _ = arena.resolve_node_style(1, false);
        assert_eq!(arena.style_resolve_count(), 7);

        // RegisterCssRule bumps version and invalidates all nodes.
        arena.apply_command(Command::RegisterCssRule {
            selector: ".btn".into(),
            props: "background-color: #222222;".into(),
        });
        assert_eq!(arena.css_rules_version(), 2);
        let updated = arena.resolve_node_style(1, false);
        assert_eq!(updated.base.bg, Some(gpui::rgb(0x222222)));
        assert_eq!(arena.style_resolve_count(), 8, "RegisterCssRule invalidates cache");

        // ClearCssRules bumps version and invalidates.
        arena.apply_command(Command::ClearCssRules);
        assert_eq!(arena.css_rules_version(), 3);
        let cleared = arena.resolve_node_style(1, false);
        assert!(cleared.base.bg.is_some()); // default button bg still present
        assert_eq!(arena.style_resolve_count(), 9, "ClearCssRules invalidates cache");
        let _ = arena.resolve_node_style(1, false);
        assert_eq!(arena.style_resolve_count(), 9);
    }

}
