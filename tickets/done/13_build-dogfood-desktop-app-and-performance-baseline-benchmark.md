# Build dogfood desktop app and performance baseline benchmark

**Size:** M

## Description

`examples/counter` (129 lines) is too small to surface real ergonomics, layout, LSP, or performance problems. Build a realistic, multi-view desktop application in `examples/` exercising Stages 1–3 end-to-end, plus a repeatable performance baseline to guide Stage 4 investments objectively.

### Scope

1. **Dogfood application (e.g., `examples/workbench/` — Local Notes & Tasks or JSON/SQLite Explorer)**:
   - Uses `jui.toml` (#10) with at least one real external Java library (e.g., a lightweight JSON/SQLite JAR or JDK `java.net.http.HttpClient` + local file persistence) and static SVG/image icons.
   - Multi-component architecture exercising every major feature from Stages 1–3:
     - Sidebar + main split layout with working scrollable lists (500+ rows).
     - Live search/filter `<input bind:value={query} />` with full caret/selection editing, `<select bind:value={filter}>`, `<input type="checkbox" bind:checked={...}>`, and multi-line `<textarea bind:value={notes}>`.
     - Reusable `DataList`, `Dialog`, and `Tabs` components built with typed `{#snippet}` / `{@render}` and `{@const}`.
     - Theme or app-store state shared via `Context` (`Context.set` / `Context.get`), `ReactiveList` + `ReactiveMap`, and `onMount` / `onDestroy`.
     - Global keyboard shortcuts (`Ctrl/Cmd+K` focus search, `Escape` close dialog, `Tab` focus cycling).
     - Async loading/saving via `{#await CompletableFuture}` and fault isolation via `<jui:boundary>`.
     - Clean `jui-lsp` experience (zero false diagnostics across all `.jui` files in the app).
2. **Repeatable performance baseline (`bench` test/script)**:
   - Measure and record baseline numbers (in `AGENT_LOG.md` or a benchmark doc):
     - Initial mount & single-row update time on a 1,000-row list (Java signal flush time, FFI command buffer byte size, Rust `DomArena` apply time, GPUI style resolution / frame time).
     - List reverse / filter / append latency (1,000 rows).
     - `jui dev` incremental rebuild + hot reload latency.
   - Use findings to file concrete, evidence-backed Stage 4 tickets (e.g., signal v2 arrays/bitmasks, virtualized list component, compiler `analyze` pass, CSS combinators, or native animations—only where measurements justify them).

### Acceptance Criteria

- The dogfood app compiles with `jui compile`, runs smoothly with `jui run`, hot-reloads cleanly with `jui dev`, and passes an automated E2E smoke test.
- Zero false diagnostics reported by `jui-lsp` across the app's `.jui` components.
- Baseline benchmark numbers are captured and any real bottlenecks discovered during dogfooding are filed as backlog tickets.

## Notes

- Depends on #7, #8, #9, #10, #11, #12 (Stage 3 capstone).
- This ticket is the gatekeeper before any Stage 4 speculative optimizations (signal engine v2, compiler `Memoizer`, animations).

- Implemented dogfood app `examples/workbench/`:
  - `jui.toml` (`[app]` name/entry/width 1100/height 760/assets `assets`, `[java]` classpath `libs/*.jar`).
  - Multi-component architecture: `App.jui`, `components/DataList.jui`, `components/Dialog.jui`, `components/Tabs.jui`, `components/StatusBar.jui`, `model/Item.java`, `model/WorkbenchContext.java`.
  - Real external helper JAR `libs/workbench-json.jar` (JSON serializer/parser `workbench.json.JsonCodec`) with source `libs/JsonCodec.java.txt`, `libs/README.md`, and rebuild script `scripts/build_workbench_lib.sh`.
  - Static SVG icons under `assets/icons/` (`search.svg`, `check.svg`, `plus.svg`, `trash.svg`) referenced via `<svg src="icons/..."/>`.
  - Exercises sidebar/main split, 520-row scrollable `DataList` (`overflow-y-auto min-h-0`), live search `bind:value` + `bind:this`, `<select bind:value>`, `<input type="checkbox" bind:checked>`, multi-line `<textarea bind:value>`, typed `{#snippet}`/`{@render}`/`{@const}`, `$bindable` (`Dialog open`, `Tabs active`), `Context.set/get` + `ReactiveList`/`ReactiveMap`, `onMount`/`onDestroy`, global Ctrl+K/Escape/Tab shortcuts, `{#await CompletableFuture}`, `{#key}`, `class:`/`style:` directives, and `<jui:boundary>` with `failed` snippet reset.
- Added automated tests:
  - `crates/jui-cli/tests/e2e_tests.rs`: `workbench_example_full_pipeline_e2e_smoke` compiles/mounts `examples/workbench` with `jui.toml` JAR classpath support (extended `support/mod.rs` to honor manifest classpath), exercises search/filter/checkbox/textarea/selection/tabs/dialog/Escape/Ctrl+K/await-save-load/theme context/boundary/reset/mutations, verifies zero leaked handlers and onDestroy on dispose.
  - `crates/jui-cli/tests/lsp_tests.rs`: `lsp_reports_zero_false_diagnostics_for_every_workbench_component` verifies zero fast + `javac` diagnostics across all 5 `.jui` files in `examples/workbench`.
- Added repeatable performance baseline:
  - `crates/jui-cli/tests/bench_tests.rs` (ignored; runs via `scripts/bench.sh`), `scripts/bench.sh`, `BENCHMARKS.md`.
  - `HeadlessDriver` now reports Java-side mount/event `TIMING` / `TIMING_MOUNT` ns to the E2E harness.
- Exact measured baseline from final `./scripts/bench.sh` run (release profile, 1,000 rows):
  - Mount: Java `40,913,354 ns` (40.91 ms), FFI buffer `261,748 B` / `15,045` commands, Rust decode `754,915 ns` (0.75 ms), Rust `DomArena` apply `2,802,385 ns` (2.80 ms), GPUI style uncached `503,347 ns` (0.50 ms), cached frame pass `2,750,074 ns` (2.75 ms) over 3,008 elements.
  - Single-row update: Java `1,262,173 ns` (1.26 ms), FFI buffer `32 B`, Rust decode `1,467 ns`, Rust apply `1,466 ns`, cached style frame `580,033 ns` (0.58 ms).
  - Reverse: Java `2,224,378 ns` (2.22 ms), buffer `24,888 B` / `2,000` commands, Rust apply `679,137 ns` (0.68 ms), decode `38,552 ns`.
  - Filter apply (`1000 -> 111`): Java `2,016,181 ns` (2.02 ms), buffer `5,678 B`, Rust apply `1,034,700 ns` (1.03 ms).
  - Filter clear (`111 -> 1000`): Java `5,093,531 ns` (5.09 ms), buffer `233,167 B`, Rust apply `1,778,231 ns` (1.78 ms).
  - Append: Java `620,262 ns` (0.62 ms), buffer `283 B`, Rust apply `5,099 ns` (5.10 µs).
  - Incremental rebuild (`examples/workbench`): `jui compile` `8,914 µs` (8.91 ms), `javac` `1,017,384 µs` (1.017 s), total `1,026,345 µs` (1.026 s).
- Evidence-backed Stage 4 follow-up recommendations (documented in `BENCHMARKS.md`; no extra tickets filed):
  - Prioritize incremental `javac`/persistent dev compiler: `javac` is 99.1% of hot-reload latency (~1.017 s vs ~8.9 ms `jui compile`).
  - Prioritize a virtualized list component / bulk range insert-remove protocol: 1,000-row mount emits 15,045 commands (261 KB) and ~40.9 ms Java; filter-clear recreates 1,000 rows (233 KB, 5.09 ms Java + 1.78 ms Rust apply).
  - Add batched reorder/range move for keyed reverse: currently 2,000 `INSERT_BEFORE` commands (24.9 KB, 2.22 ms Java + 0.68 ms Rust apply).
  - Investigate finer-grained `ReactiveList` per-item signals only if profiling confirms coarse version recompute dominates single-row update Java time (1.26 ms vs 0.62 ms append; FFI/Rust side already 32 B / 1.47 µs).
  - Style resolution is not a bottleneck (0.50 ms uncached / 0.58 ms cached frame over 3,008 elements); defer CSS combinators/`:where()` and compiler `Memoizer`/native animation work.
- Neon code review fixes applied:
  - Fixed `DomArena::resolve_node_style` (`crates/jui-gpui/src/dom.rs`) cloning `tag`/`classes`/`style` before cache lookup; warm cached style pass over 3,008 elements dropped to `0.44–0.47 ms` (faster than uncached `0.58 ms`).
  - Fixed `examples/workbench/App.jui`: replaced `activeTab == "tasks"` with `"tasks".equals(activeTab)`, changed `clearCompleted()` to single-batch `tasks.removeIf(Item::done)` with `selectedId` reset, made `saveWorkspace()` serialize all tasks asynchronously via `CompletableFuture.supplyAsync(...)` (exercising `{#await}` `{:pending}` → `{:then}`), and cleared `searchFocused` on `Escape`/`clearSearch`.
  - Fixed `examples/workbench/components/Tabs.jui`: null-safe `java.util.Objects.equals(active, tab)`.
  - Hardened `examples/workbench/libs/JsonCodec.java.txt` (RFC 8259 strict number grammar, non-finite float/double rejection, strict ASCII hex `\uXXXX`, ASCII whitespace) and rebuilt `examples/workbench/libs/workbench-json.jar`.
  - Upgraded `crates/jui-cli/tests/bench_tests.rs` (proper JVM warmup, 7-sample odd medians + true even median, opcode breakdown `insert_before`/`set_text`, cold-JVM mount label, RAII temp dir guard) and `e2e_tests.rs` (added `E2eSession::pump()`, async save verification, `task-remove` + `clear-done` assertions).
  - Updated `BENCHMARKS.md` with post-fix baseline numbers:
    - Mount (cold JVM, 1,000 rows): Java `42.29 ms`, FFI `261,748 B` (`15,045` cmds), Rust decode `0.90 ms`, apply `2.84 ms`, style uncached `0.58 ms` / cached cold `2.88 ms` / cached warm `0.47 ms`.
    - Update one (warmed): Java `0.67 ms`, `33 B` (`2` cmds), Rust apply `1.40 µs`, cached style frame `0.44 ms`.
    - Reverse (warmed): Java `1.61 ms`, `24,888 B` (`2,000` cmds = `999 INSERT_BEFORE` + `1,001 SET_TEXT`), Rust apply `0.55 ms`.
    - Filter apply (`1000 -> 111`): Java `1.72 ms`, `5,678 B` (`1,001` cmds), Rust apply `1.19 ms`.
    - Filter clear (`111 -> 1000`): Java `2.79 ms`, `233,167 B` (`13,447` cmds), Rust apply `1.50 ms`.
    - Append: Java `0.22 ms`, `283 B` (`16` cmds), Rust apply `4.61 µs`.
    - Rebuild (`examples/workbench`): `jui compile` `8.79 ms`, `javac` `995.8 ms`, total `1,004.6 ms`.
  - Filed concrete Stage 4 backlog tickets per AC #3: `#14` (programmatic focus protocol & `Element.focus()`), `#15` (incremental `javac` rebuild latency), `#16` (virtualized list component).
- Verification: full suite `(cd tree-sitter-jui && tree-sitter test) && ./scripts/verify.sh && ./scripts/bench.sh` green.
