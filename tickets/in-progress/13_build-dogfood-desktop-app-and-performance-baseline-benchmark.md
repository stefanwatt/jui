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
