# Extend FFI protocol v0.2 and add Java DOM diff caches

**Size:** S

## Description

The v0.1 FFI protocol (`SPEC.md` §3, opcodes `0x01`..`0x0B`) lacks attribute removal, dedicated non-text structural anchors, fast subtree clearing, and CSS rule clearing for hot reload. Additionally, Java `Element` and `TextNode` emit FFI commands unconditionally even when the value did not change.

### Scope

1. **New binary protocol opcodes** (update `SPEC.md`, `java/jui-runtime/src/main/java/dev/jui/ffi/CommandBuffer.java`, `crates/jui-gpui/src/protocol.rs`, `crates/jui-gpui/src/dom.rs`, and `crates/jui-gpui/src/render.rs`):
   - `0x0C OP_CREATE_ANCHOR`: `node_id: u32` — creates `NodeKind::Anchor` in `DomArena` (renders nothing, never interferes with adjacent text coalescing).
   - `0x0D OP_REMOVE_ATTR`: `node_id: u32`, `key_len: u16`, `key_utf8: [u8; key_len]` — removes `key` (lowercased) from `ElementData.attrs`.
   - `0x0E OP_CLEAR_CHILDREN`: `parent_id: u32` — removes all child subtrees of `parent_id` in a single FFI command.
   - `0x0F OP_CLEAR_CSS_RULES`: no payload — clears `DomArena.css_rules` (used by `DevRunner` hot reload in #10 so stale scope-hash CSS rules don't accumulate forever).
2. **Java DOM node types & methods**:
   - Add `AnchorNode extends Node` (updating `public sealed class Node permits Element, TextNode, AnchorNode`) and change `Dom.createAnchor()` to return `AnchorNode` emitting `OP_CREATE_ANCHOR` (update `crates/jui-compiler/src/codegen.rs` where `TextNode __anchor_N = Dom.createAnchor()` is emitted to use `AnchorNode` or `Node`).
   - Add `Element.removeAttr(String key)` and `Dom.clearCssRules()`.
   - Update `Element.setAttr(String key, String value)`: if `value == null`, call `removeAttr(key)`.
3. **Java-side diff caches on `Node` subclasses**:
   - `TextNode`: cache `lastText`; skip `Dom.emitSetText` when `Objects.equals(lastText, text)`.
   - `Element`: cache `lastClass` and `Map<String, String> lastAttrs`; skip `Dom.emitSetClass` / `Dom.emitSetAttr` / `Dom.emitRemoveAttr` when unchanged.
   - Note: For controlled `<input>` / `<textarea>` where native keystrokes mutate `value` on the Rust side, provide a package-private or explicit `Element.syncAttrFromNative(String key, String value)` (or skip cache suppression for `"value"` when needed) so resetting `draft = ""` after typing always sends `SET_ATTR("value", "")` even if Java's cached value happened to match or diverge! Verify this edge case explicitly in tests.

### Acceptance Criteria

- All 4 new opcodes encode in Java `CommandBuffer` and decode/apply cleanly in Rust `jui-gpui` with round-trip unit tests on both sides.
- Calling `setText("same")`, `setClass("same")`, or `setAttr("title", "same")` twice emits only 1 FFI command.
- Typing into an `<input>` and resetting the bound state to `""` reliably clears the native input.
- `SPEC.md` §3 is updated to document opcodes `0x0C`..`0x0F`.
- All Rust, Java, and E2E tests pass.

## Notes

- Unblocks #4 (style caching / focus), #6 (`style:` null removal), #10 (`jui dev` CSS rule GC), and #12 (`BranchManager` anchors).
