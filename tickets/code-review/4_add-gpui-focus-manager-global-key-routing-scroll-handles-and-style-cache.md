# Add GPUI focus manager, global key routing, scroll handles, and style cache

**Size:** M

## Description

`crates/jui-gpui/src/render.rs` currently blocks real desktop applications in four ways:
1. Focus is hardcoded to `focused_input_id: Option<u32>` (buttons/widgets cannot take focus; no `Tab` navigation; no `focus`/`blur` events).
2. `handle_key_down` returns early when `focused_input_id` is `None`, so global keyboard shortcuts (e.g., `Ctrl+K`, `Escape`) do nothing unless an `<input>` is focused.
3. `overflow-y-auto`/`overflow-y-scroll` sets raw `st.overflow.y` on `StyleRefinement` without wiring GPUI's stateful scroll container / `ScrollHandle`, so long lists cannot be scrolled reliably.
4. `render_element` calls `resolve_element_style` on every node on every frame, linearly scanning all `CssRule`s and re-parsing every Tailwind class and inline style string.

### Scope

1. **Generalized focus management (`crates/jui-gpui/src/render.rs` & `dom.rs`)**:
   - Replace `focused_input_id` with `focused_node_id: Option<u32>`.
   - Define focusability rules: `input`, `textarea`, `button`, `select`, or any element with non-negative `tabindex` (unless `disabled` attribute is present).
   - Handle `Tab` and `Shift+Tab` in `handle_key_down` to cycle `focused_node_id` in DOM tree pre-order.
   - Emit `EVENT_FOCUS` (`4`) and `EVENT_BLUR` (`5`) on focus transitions (add constants and `Element.onFocus`/`onBlur` + compiler `onfocus`/`onblur` + LSP completions in `features.rs`).
   - Support `:focus` pseudo-class in `crates/jui-gpui/src/style.rs` (alongside `:hover`).
2. **Global & bubbling keyboard routing**:
   - Dispatch `EVENT_KEYDOWN` (`3`) and add `EVENT_KEYUP` (`6`, wired via GPUI `on_key_up`) even when `focused_node_id` is `None` (bubbling from `focused_node_id` up to `ROOT_NODE_ID`, or checking root/document listeners when unfocused).
   - Enrich `KeyEvent` payload to include modifiers (`key`, `ctrl`, `shift`, `alt`, `meta` — e.g., backward-compatible structured encoding or `KeyEvent(String key, boolean ctrl, boolean shift, boolean alt, boolean meta)` with helper `KeyEvent(String key)` / updated `SPEC.md`).
3. **Working GPUI scroll containers**:
   - Maintain `scroll_handles: HashMap<u32, gpui::ScrollHandle>` in `RootView` (pruned when nodes are removed).
   - When an element's resolved style has `Overflow::Scroll` on Y or X, wire GPUI's `.overflow_y_scroll()` / `.overflow_x_scroll()` and `.track_scroll(handle)` on the stateful `div().id(...)`, and ensure flex children don't refuse to shrink (`min_h(px(0.))` / `min_w(px(0.))` when appropriate or expose `min-h-0` / `min-w-0` Tailwind classes).
4. **Per-node resolved style cache**:
   - Track a monotonic `css_rules_version: u64` on `DomArena` (incremented on `RegisterCssRule` / `ClearCssRules`).
   - Cache `ResolvedStyle` per element (keyed/validated against `css_rules_version`, node style-dirty flag set on `SetClass` / `SetAttr("style"|"disabled")` / `RemoveAttr`, and `is_focused`).
   - Recompute `resolve_element_style` only when invalidated, eliminating $O(\text{nodes} \times \text{rules})$ per-frame parsing overhead.

### Acceptance Criteria

- Pressing `Tab` / `Shift+Tab` moves focus across buttons and inputs, triggering `onfocus`/`onblur` and `:focus` styling.
- Registering `onkeydown` on the root wrapper container receives `Ctrl+K` / `Escape` even when no `<input>` is focused, with accurate modifier flags on `KeyEvent`.
- Rendering a container with `class="h-64 overflow-y-auto"` and 100 child rows scrolls smoothly via mouse wheel/trackpad.
- Style cache unit tests verify `resolve_element_style` is not recomputed across repeated renders when classes/attrs/rules/focus are unchanged, and *is* invalidated on `SetClass`, `SetAttr("style")`, focus change, or `RegisterCssRule`.
- `SPEC.md` §2 event constants and `crates/jui-lsp/src/features.rs` completions are updated.

## Notes

- Depends on #3 (uses `OP_REMOVE_ATTR` / `OP_CLEAR_CSS_RULES` / `Anchor` cleanup cleanly).
- Unblocks #5 (text input + widgets).

### Implementation summary (Ticket #4)

Implemented all four scope items:
- Generalized focus manager in `crates/jui-gpui/src/render.rs` / `dom.rs` (`focused_node_id`, focusable rules, pre-order Tab/Shift+Tab cycling, `EVENT_FOCUS`/`EVENT_BLUR` dispatch, `:focus` CSS + Tailwind `focus:` support).
- Global/bubbling keyboard routing for `EVENT_KEYDOWN` and new `EVENT_KEYUP` (GPUI `on_key_up`), with structured `key|ctrl|shift|alt|meta` payloads, legacy plain payload parsing, `Element.onFocus/onBlur/onKeyUp`, compiler `onfocus/onblur/onkeyup`, LSP completions/shadow mapping, and `SPEC.md` updates.
- Stateful GPUI scroll containers backed by per-node `ScrollHandle`s (`overflow_y_scroll`/`overflow_x_scroll`/`track_scroll`), pruned on node removal, with `min-h-0`/`min-w-0` and overflow utility coverage/completions.
- Per-node resolved style cache on `DomArena` with monotonic `css_rules_version`, style-dirty invalidation (`SetClass`, `SetAttr("style"|"disabled")`, `RemoveAttr`), focus-state validation, and `RegisterCssRule`/`ClearCssRules` version bumps.

Tests: `cargo test --workspace` (all pass: compiler 11, jui-gpui 15, lsp/shadow/features etc. 0 failures) and Java `RuntimeTest` (17 passed, 0 failed).
