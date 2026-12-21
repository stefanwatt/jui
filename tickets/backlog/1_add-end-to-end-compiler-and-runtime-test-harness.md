# Add end-to-end compiler and runtime test harness

**Size:** S

## Description

Right now `crates/jui-compiler/tests/compiler_tests.rs` only asserts substrings on generated `.java` source, `java/jui-runtime/src/test/java/dev/jui/RuntimeTest.java` tests hand-written Java components, and `crates/jui-gpui` tests hand-crafted byte buffers. Nothing automatically verifies the full pipeline: `.jui` source → `jui-compiler` → `javac` → Java runtime mounting → binary FFI command buffer → Rust `decode_commands` + `DomArena` → event dispatch round-trip.

Build a fast, headless E2E test harness that runs as part of normal test execution so every future compiler, runtime, and protocol ticket can add real round-trip regression tests without opening a GPUI window.

### Scope

1. **Java headless test driver** (under `java/jui-runtime/src/test/java/dev/jui/` or a dedicated test helper class):
   - Loads a compiled `.jui` entry component from a temporary classes dir.
   - Mounts it with `Dom.resetForTesting(capturingSink)` and emits captured binary command buffers (e.g., to stdout or a file / scripted protocol over stdin/stdout so Rust can feed synthetic events like `CLICK <cbId>`, `INPUT <cbId> <text>`, `KEYDOWN <cbId> <key>` and capture each resulting command buffer).
2. **Rust E2E integration test suite** (e.g., `crates/jui-cli/tests/e2e_tests.rs`):
   - Compiles `.jui` test fixtures (starting with `examples/counter` plus focused inline fixtures) via `jui_compiler::compile_component` / `compile_file`.
   - Compiles generated `.java` files + `java/jui-runtime` classes using `javac`.
   - Runs the headless Java driver, decodes every flushed command buffer through `jui_gpui::protocol::decode_commands`, applies them to `jui_gpui::dom::DomArena`, and asserts:
     - Expected DOM tree structure, text content, classes, attributes, and CSS rules.
     - Event round-trips (e.g., clicking `+1 Increment` updates count and doubled text; typing into `<input>` + clicking `Add` appends a `TodoRow`; removing all items toggles `{#if isEmpty}`).
     - Zero leaked event handlers (`EventRegistry.registeredCount()`) after branch unmount / dispose.
3. **Single verification script / documented command**:
   - Ensure `java/jui-runtime` build + `RuntimeTest` + Rust workspace `cargo test` (including E2E) can be run cleanly with clear failure output if `javac`/`java` is missing.

### Acceptance Criteria

- Running `cargo test` compiles `examples/counter/App.jui` + `TodoRow.jui`, compiles them with `javac`, mounts them headlessly, dispatches real click/input events, feeds the binary commands into `jui_gpui::dom::DomArena`, and verifies the resulting DOM tree.
- Adding a new `.jui` E2E test case takes <20 lines of Rust test code.
- All existing Rust (`cargo test`), grammar (`tree-sitter-jui`), and Java (`RuntimeTest`) tests continue to pass.

## Notes

- Stage 1 foundation ticket (unblocks confident iteration on #2–#12).
- Keep the harness headless (no X11/Wayland display required) so it works reliably in CI and agent sandboxes.
