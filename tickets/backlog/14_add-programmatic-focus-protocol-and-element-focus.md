# Add programmatic focus protocol and Element.focus

**Size:** S

## Description

Dogfooding examples/workbench (#13) surfaced a missing primitive: global shortcut Ctrl+K binds the search <input> with bind:this={searchInput}, but Element has no focus() method and the FFI binary protocol has no OP_FOCUS_NODE command to move native GPUI keyboard focus programmatically.

Scope:
- Add OP_FOCUS_NODE (and optional OP_BLUR_NODE) to the Java CommandBuffer and Rust jui-gpui protocol decoder + DomArena/JuiView focus state.
- Expose Element.focus() / Element.blur() in java/jui-runtime (with UI-thread check and no-op guard for unmounted/disabled elements).
- Wire Ctrl+K in examples/workbench/App.jui to call searchInput.focus() directly instead of toggling a synthetic CSS class.
- Add Java runtime, jui-gpui, and E2E tests covering programmatic focus and blur.

## Notes

