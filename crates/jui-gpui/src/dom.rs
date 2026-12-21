//! Retained DOM arena indexed by client-assigned `u32` node IDs.
//!
//! Node ID `0` is reserved for the virtual document root whose children hold
//! the top-level mounted component elements.

use std::collections::HashMap;

use crate::protocol::Command;
use crate::style::CssRule;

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

/// Retained DOM tree + registered CSS rules.
#[derive(Debug)]
pub struct DomArena {
    nodes: HashMap<u32, DomNode>,
    css_rules: Vec<CssRule>,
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
                }),
            },
        );
        Self {
            nodes,
            css_rules: Vec::new(),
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
        if let Some(DomNode {
            kind: NodeKind::Element(el),
            ..
        }) = self.nodes.get_mut(&node_id)
        {
            el.attrs.insert(key.to_owned(), value);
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
        }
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
        self.css_rules.clear();
    }

    /// Applies a single decoded [`Command`] to the arena.
    pub fn apply_command(&mut self, cmd: Command) {
        match cmd {
            Command::CreateElement { node_id, tag } => {
                if node_id == ROOT_NODE_ID {
                    return;
                }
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
                        }),
                    },
                );
            }
            Command::CreateText { node_id, text } => {
                if node_id == ROOT_NODE_ID {
                    return;
                }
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
                }
            }
            Command::SetAttr {
                node_id,
                key,
                value,
            } => {
                if let Some(DomNode {
                    kind: NodeKind::Element(el),
                    ..
                }) = self.nodes.get_mut(&node_id)
                {
                    el.attrs.insert(key.to_ascii_lowercase(), value);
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
}
