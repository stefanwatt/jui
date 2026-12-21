# Upgrade GPUI text input and add core desktop form widgets

**Size:** M

## Description

`crates/jui-gpui/src/render.rs` currently renders `<input>` as a toy `div` that only appends to the end of the string and pops the last character on Backspace, and lacks basic desktop controls (`checkbox`, `select`, `textarea`, `img`, `svg`, `disabled`, hover/mouse events). Real desktop applications—and `bind:value` / `bind:checked` (#7)—cannot function without these controls.

### Scope

1. **Real editable `<input>` and `<textarea>` in `crates/jui-gpui`**:
   - Maintain per-node `TextInputState` (`cursor: usize` char offset, `selection_anchor: Option<usize>`, `scroll_x: f32`) in `RootView` (cleaned up on node removal).
   - Keyboard editing:
     - `Left` / `Right` / `Home` / `End` (plus `Ctrl/Alt+Left/Right` word jump).
     - `Shift` + movement extends/updates selection range; visual highlight band rendered for selected text.
     - `Backspace` / `Delete` delete selection if active, otherwise delete char before/after cursor.
     - `Ctrl/Cmd+A` (select all), `Ctrl/Cmd+C` (copy selection to GPUI clipboard), `Ctrl/Cmd+X` (cut), `Ctrl/Cmd+V` (paste at cursor replacing selection).
     - Typing any printable character inserts at cursor (replacing selection if active).
   - Controlled value reconciliation: when Java echoes back `SET_ATTR("value", v)` with the same string already held by native `DomArena`, preserve `cursor` and `selection_anchor`; when Java sets a *different* value (e.g., clearing `draft = ""` or formatting), clamp `cursor` into `0..=new_len` and clear selection.
   - `<textarea>`: multi-line editing (`Enter` inserts `\n`, `Up`/`Down` move lines, vertical scroll via `ScrollHandle` from #4).
2. **Core form & media widgets**:
   - `<input type="checkbox">` (and/or `<checkbox>`): renders check box + tick indicator when `checked` attribute is `"true"`, toggles on click or `Space` when focused, emits `EVENT_CHANGE` (`7`) with payload `"true"`/`"false"`.
   - `<select>` with `<option value="...">Label</option>` children: clicking or pressing `Enter`/`Space` opens a GPUI anchored dropdown list (`deferred(...)` overlay), supports `Up`/`Down`/`Enter`/`Escape` and click selection, updates `value`, emits `EVENT_CHANGE` (`7`) with selected option value.
   - `<img>`: reads `src` attribute (local file path resolved relative to app/assets dir) and renders via `gpui::img(...)` honoring width/height/border-radius styles.
   - `<svg>`: renders SVG asset by `src` via `gpui::svg().path(...)` with `text_color` tinting (for crisp desktop icons).
   - `disabled` attribute on interactive elements (`button`, `input`, `textarea`, `select`): blocks click/input/focus and enables `:disabled` pseudo-class styling in `style.rs`.
3. **Additional pointer events**:
   - Add `EVENT_CHANGE` (`7`), `EVENT_MOUSEENTER` (`8`), `EVENT_MOUSELEAVE` (`9`), `EVENT_MOUSEDOWN` (`10`), `EVENT_MOUSEUP` (`11`) across `SPEC.md`, `protocol.rs`, `render.rs`, `EventRegistry.java`, `Element.java`, and `jui-compiler/src/codegen.rs` (`onchange`, `onmouseenter`, `onmouseleave`, `onmousedown`, `onmouseup`).
4. **LSP lockstep**:
   - Update `crates/jui-lsp/src/features.rs` (`HTML_ELEMENTS`, `BUILTIN_ATTRS`) with `textarea`, `select`, `option`, `img`, `svg`, `type`, `checked`, `disabled`, `src`, and all new `on*` event attributes.

### Acceptance Criteria

- Pure Rust unit tests cover `TextInputState` editing operations (insert in middle, Backspace/Delete, Shift-selection, select-all/cut/copy/paste, controlled value echo preserving cursor vs. external reset clamping cursor).
- E2E tests cover checkbox toggling (`EVENT_CHANGE`), select option switching (`EVENT_CHANGE`), disabled button ignoring clicks, and `<textarea>` multi-line input.
- `jui-lsp` offers completions for the new tags and attributes.

## Notes

- Depends on #4 (focus manager, key routing, scroll handles, style cache).
- Unblocks #7 (`bind:value` / `bind:checked`).

### Implementation summary

- Added `crates/jui-gpui/src/text_input.rs` with pure-Rust `TextInputState` (char-based cursor, selection anchor, horizontal scroll, word/line navigation, select/copy/cut/paste, multi-line movement, controlled value reconciliation) and thorough unit tests.
- Upgraded `crates/jui-gpui/src/render.rs`: real editable `<input>` and `<textarea>` with selection highlight bands, clipboard shortcuts, controlled echo/reset handling, and textarea `ScrollHandle`; checkbox inputs/aliases; `<select>` with `deferred(anchored(...))` dropdown; `<img>` via `gpui::img`; `<svg>` via `gpui::svg().path(...)` with `text_color`; disabled interaction blocking; mouse enter/leave/down/up events.
- Added `EVENT_CHANGE` (7), `EVENT_MOUSEENTER` (8), `EVENT_MOUSELEAVE` (9), `EVENT_MOUSEDOWN` (10), `EVENT_MOUSEUP` (11) to SPEC, protocol, render, Java `EventRegistry`/`Element`, HeadlessDriver, E2E harness, and compiler codegen (`onchange`, `onmouseenter`, `onmouseleave`, `onmousedown`, `onmouseup`).
- Added `:disabled` selector/Tailwind `disabled:` support in `style.rs` and disabled style cache invalidation in `DomArena`.
- Updated LSP `HTML_ELEMENTS`, `BUILTIN_ATTRS`, `:disabled` completion, and shadow event typing for new tags/attrs/events.
- Added E2E fixture coverage for checkbox/select `EVENT_CHANGE`, textarea multi-line input, disabled button focus/style, mouseenter dispatch, and media `src` attributes, plus Java `RuntimeTest` coverage for new event constants/handlers.

### Verification

- `./scripts/verify.sh` passes with 0 failures:
  - JUI Runtime Tests: 25 passed, 0 failed
  - jui-gpui: 28 passed; jui-lsp: 17 passed; jui-compiler: 12 passed; tree-sitter-jui: 4 passed
  - E2E tests: 4 passed; LSP integration tests: 1 passed
