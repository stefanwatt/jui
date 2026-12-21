//! Binary command buffer protocol decoder (little-endian), per SPEC.md.

use std::fmt;

/// DOM event type constants shared with the Java runtime.
pub const EVENT_CLICK: u8 = 1;
pub const EVENT_INPUT: u8 = 2;
pub const EVENT_KEYDOWN: u8 = 3;
pub const EVENT_FOCUS: u8 = 4;
pub const EVENT_BLUR: u8 = 5;
pub const EVENT_KEYUP: u8 = 6;
pub const EVENT_CHANGE: u8 = 7;
pub const EVENT_MOUSEENTER: u8 = 8;
pub const EVENT_MOUSELEAVE: u8 = 9;
pub const EVENT_MOUSEDOWN: u8 = 10;
pub const EVENT_MOUSEUP: u8 = 11;

/// Command opcodes.
pub const OP_CREATE_ELEMENT: u8 = 0x01;
pub const OP_CREATE_TEXT: u8 = 0x02;
pub const OP_REMOVE_NODE: u8 = 0x03;
pub const OP_APPEND_CHILD: u8 = 0x04;
pub const OP_INSERT_BEFORE: u8 = 0x05;
pub const OP_SET_TEXT: u8 = 0x06;
pub const OP_SET_CLASS: u8 = 0x07;
pub const OP_SET_ATTR: u8 = 0x08;
pub const OP_REGISTER_EVENT: u8 = 0x09;
pub const OP_UNREGISTER_EVENT: u8 = 0x0A;
pub const OP_REGISTER_CSS_RULE: u8 = 0x0B;
pub const OP_CREATE_ANCHOR: u8 = 0x0C;
pub const OP_REMOVE_ATTR: u8 = 0x0D;
pub const OP_CLEAR_CHILDREN: u8 = 0x0E;
pub const OP_CLEAR_CSS_RULES: u8 = 0x0F;

/// Decoded DOM mutation command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    CreateElement {
        node_id: u32,
        tag: String,
    },
    CreateText {
        node_id: u32,
        text: String,
    },
    RemoveNode {
        node_id: u32,
    },
    AppendChild {
        parent_id: u32,
        child_id: u32,
    },
    InsertBefore {
        parent_id: u32,
        child_id: u32,
        anchor_id: u32,
    },
    SetText {
        node_id: u32,
        text: String,
    },
    SetClass {
        node_id: u32,
        class: String,
    },
    SetAttr {
        node_id: u32,
        key: String,
        value: String,
    },
    RegisterEvent {
        node_id: u32,
        event_type: u8,
        callback_id: u32,
    },
    UnregisterEvent {
        node_id: u32,
        event_type: u8,
    },
    RegisterCssRule {
        selector: String,
        props: String,
    },
    CreateAnchor {
        node_id: u32,
    },
    RemoveAttr {
        node_id: u32,
        key: String,
    },
    ClearChildren {
        parent_id: u32,
    },
    ClearCssRules,
}

/// Errors encountered while decoding a binary command buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    UnexpectedEof { offset: usize, needed: usize },
    InvalidUtf8 { offset: usize },
    UnknownOpcode { offset: usize, opcode: u8 },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::UnexpectedEof { offset, needed } => {
                write!(f, "unexpected EOF at offset {offset} (needed {needed} bytes)")
            }
            DecodeError::InvalidUtf8 { offset } => {
                write!(f, "invalid UTF-8 string at offset {offset}")
            }
            DecodeError::UnknownOpcode { offset, opcode } => {
                write!(f, "unknown opcode 0x{opcode:02X} at offset {offset}")
            }
        }
    }
}

impl std::error::Error for DecodeError {}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.buf.len()
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], DecodeError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(DecodeError::UnexpectedEof {
                offset: self.pos,
                needed: len,
            })?;
        if end > self.buf.len() {
            return Err(DecodeError::UnexpectedEof {
                offset: self.pos,
                needed: len,
            });
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, DecodeError> {
        let bytes = self.read_bytes(1)?;
        Ok(bytes[0])
    }

    fn read_u16(&mut self) -> Result<u16, DecodeError> {
        let bytes = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, DecodeError> {
        let bytes = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_str_u16(&mut self) -> Result<String, DecodeError> {
        let len = self.read_u16()? as usize;
        let start = self.pos;
        let bytes = self.read_bytes(len)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| DecodeError::InvalidUtf8 { offset: start })
    }

    fn read_str_u32(&mut self) -> Result<String, DecodeError> {
        let len = self.read_u32()? as usize;
        let start = self.pos;
        let bytes = self.read_bytes(len)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| DecodeError::InvalidUtf8 { offset: start })
    }
}

/// Decodes a packed little-endian binary command buffer into a sequence of [`Command`]s.
pub fn decode_commands(buf: &[u8]) -> Result<Vec<Command>, DecodeError> {
    let mut reader = Reader::new(buf);
    let mut commands = Vec::new();

    while !reader.is_eof() {
        let op_offset = reader.pos;
        let opcode = reader.read_u8()?;
        let cmd = match opcode {
            OP_CREATE_ELEMENT => {
                let node_id = reader.read_u32()?;
                let tag = reader.read_str_u16()?;
                Command::CreateElement { node_id, tag }
            }
            OP_CREATE_TEXT => {
                let node_id = reader.read_u32()?;
                let text = reader.read_str_u32()?;
                Command::CreateText { node_id, text }
            }
            OP_REMOVE_NODE => {
                let node_id = reader.read_u32()?;
                Command::RemoveNode { node_id }
            }
            OP_APPEND_CHILD => {
                let parent_id = reader.read_u32()?;
                let child_id = reader.read_u32()?;
                Command::AppendChild {
                    parent_id,
                    child_id,
                }
            }
            OP_INSERT_BEFORE => {
                let parent_id = reader.read_u32()?;
                let child_id = reader.read_u32()?;
                let anchor_id = reader.read_u32()?;
                Command::InsertBefore {
                    parent_id,
                    child_id,
                    anchor_id,
                }
            }
            OP_SET_TEXT => {
                let node_id = reader.read_u32()?;
                let text = reader.read_str_u32()?;
                Command::SetText { node_id, text }
            }
            OP_SET_CLASS => {
                let node_id = reader.read_u32()?;
                let class = reader.read_str_u32()?;
                Command::SetClass { node_id, class }
            }
            OP_SET_ATTR => {
                let node_id = reader.read_u32()?;
                let key = reader.read_str_u16()?;
                let value = reader.read_str_u32()?;
                Command::SetAttr {
                    node_id,
                    key,
                    value,
                }
            }
            OP_REGISTER_EVENT => {
                let node_id = reader.read_u32()?;
                let event_type = reader.read_u8()?;
                let callback_id = reader.read_u32()?;
                Command::RegisterEvent {
                    node_id,
                    event_type,
                    callback_id,
                }
            }
            OP_UNREGISTER_EVENT => {
                let node_id = reader.read_u32()?;
                let event_type = reader.read_u8()?;
                Command::UnregisterEvent {
                    node_id,
                    event_type,
                }
            }
            OP_REGISTER_CSS_RULE => {
                let selector = reader.read_str_u16()?;
                let props = reader.read_str_u32()?;
                Command::RegisterCssRule { selector, props }
            }
            OP_CREATE_ANCHOR => {
                let node_id = reader.read_u32()?;
                Command::CreateAnchor { node_id }
            }
            OP_REMOVE_ATTR => {
                let node_id = reader.read_u32()?;
                let key = reader.read_str_u16()?;
                Command::RemoveAttr { node_id, key }
            }
            OP_CLEAR_CHILDREN => {
                let parent_id = reader.read_u32()?;
                Command::ClearChildren { parent_id }
            }
            OP_CLEAR_CSS_RULES => Command::ClearCssRules,
            other => {
                return Err(DecodeError::UnknownOpcode {
                    offset: op_offset,
                    opcode: other,
                });
            }
        };
        commands.push(cmd);
    }

    Ok(commands)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_str_u16(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as u16).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    fn push_str_u32(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    #[test]
    fn decode_all_fifteen_opcodes() {
        let mut buf = Vec::new();

        // 0x01 CREATE_ELEMENT
        buf.push(OP_CREATE_ELEMENT);
        buf.extend_from_slice(&1u32.to_le_bytes());
        push_str_u16(&mut buf, "div");

        // 0x02 CREATE_TEXT
        buf.push(OP_CREATE_TEXT);
        buf.extend_from_slice(&2u32.to_le_bytes());
        push_str_u32(&mut buf, "Hello JUI!");

        // 0x03 REMOVE_NODE
        buf.push(OP_REMOVE_NODE);
        buf.extend_from_slice(&99u32.to_le_bytes());

        // 0x04 APPEND_CHILD
        buf.push(OP_APPEND_CHILD);
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());

        // 0x05 INSERT_BEFORE
        buf.push(OP_INSERT_BEFORE);
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());

        // 0x06 SET_TEXT
        buf.push(OP_SET_TEXT);
        buf.extend_from_slice(&2u32.to_le_bytes());
        push_str_u32(&mut buf, "Updated");

        // 0x07 SET_CLASS
        buf.push(OP_SET_CLASS);
        buf.extend_from_slice(&1u32.to_le_bytes());
        push_str_u32(&mut buf, "flex flex-col gap-4");

        // 0x08 SET_ATTR
        buf.push(OP_SET_ATTR);
        buf.extend_from_slice(&1u32.to_le_bytes());
        push_str_u16(&mut buf, "placeholder");
        push_str_u32(&mut buf, "Type here...");

        // 0x09 REGISTER_EVENT
        buf.push(OP_REGISTER_EVENT);
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.push(EVENT_CLICK);
        buf.extend_from_slice(&42u32.to_le_bytes());

        // 0x0A UNREGISTER_EVENT
        buf.push(OP_UNREGISTER_EVENT);
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.push(EVENT_CLICK);

        // 0x0B REGISTER_CSS_RULE
        buf.push(OP_REGISTER_CSS_RULE);
        push_str_u16(&mut buf, ".btn.jui-abc123:hover");
        push_str_u32(&mut buf, "background-color: #45475a; padding: 8px 14px;");

        // 0x0C CREATE_ANCHOR
        buf.push(OP_CREATE_ANCHOR);
        buf.extend_from_slice(&7u32.to_le_bytes());

        // 0x0D REMOVE_ATTR
        buf.push(OP_REMOVE_ATTR);
        buf.extend_from_slice(&1u32.to_le_bytes());
        push_str_u16(&mut buf, "title");

        // 0x0E CLEAR_CHILDREN
        buf.push(OP_CLEAR_CHILDREN);
        buf.extend_from_slice(&1u32.to_le_bytes());

        // 0x0F CLEAR_CSS_RULES
        buf.push(OP_CLEAR_CSS_RULES);

        let cmds = decode_commands(&buf).expect("should decode cleanly");
        assert_eq!(cmds.len(), 15);
        assert_eq!(
            cmds[0],
            Command::CreateElement {
                node_id: 1,
                tag: "div".into()
            }
        );
        assert_eq!(
            cmds[1],
            Command::CreateText {
                node_id: 2,
                text: "Hello JUI!".into()
            }
        );
        assert_eq!(cmds[2], Command::RemoveNode { node_id: 99 });
        assert_eq!(
            cmds[3],
            Command::AppendChild {
                parent_id: 0,
                child_id: 1
            }
        );
        assert_eq!(
            cmds[4],
            Command::InsertBefore {
                parent_id: 1,
                child_id: 2,
                anchor_id: 0
            }
        );
        assert_eq!(
            cmds[5],
            Command::SetText {
                node_id: 2,
                text: "Updated".into()
            }
        );
        assert_eq!(
            cmds[6],
            Command::SetClass {
                node_id: 1,
                class: "flex flex-col gap-4".into()
            }
        );
        assert_eq!(
            cmds[7],
            Command::SetAttr {
                node_id: 1,
                key: "placeholder".into(),
                value: "Type here...".into()
            }
        );
        assert_eq!(
            cmds[8],
            Command::RegisterEvent {
                node_id: 1,
                event_type: EVENT_CLICK,
                callback_id: 42
            }
        );
        assert_eq!(
            cmds[9],
            Command::UnregisterEvent {
                node_id: 1,
                event_type: EVENT_CLICK
            }
        );
        assert_eq!(
            cmds[10],
            Command::RegisterCssRule {
                selector: ".btn.jui-abc123:hover".into(),
                props: "background-color: #45475a; padding: 8px 14px;".into()
            }
        );
        assert_eq!(cmds[11], Command::CreateAnchor { node_id: 7 });
        assert_eq!(
            cmds[12],
            Command::RemoveAttr {
                node_id: 1,
                key: "title".into()
            }
        );
        assert_eq!(cmds[13], Command::ClearChildren { parent_id: 1 });
        assert_eq!(cmds[14], Command::ClearCssRules);
    }

    #[test]
    fn decode_errors_on_truncated_or_unknown_opcode() {
        assert!(matches!(
            decode_commands(&[0xFF]),
            Err(DecodeError::UnknownOpcode {
                offset: 0,
                opcode: 0xFF
            })
        ));
        assert!(matches!(
            decode_commands(&[OP_REMOVE_NODE, 0x01, 0x02]),
            Err(DecodeError::UnexpectedEof {
                offset: 1,
                needed: 4
            })
        ));
    }
}
