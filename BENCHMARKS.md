# JUI Performance Baseline

Repeatable baseline captured by [`scripts/bench.sh`](scripts/bench.sh) using the
1,000-row list fixture in `crates/jui-cli/tests/bench_tests.rs` plus the
`examples/workbench` incremental rebuild path.

## Reproduction

```sh
./scripts/bench.sh
```

The script compiles the Java runtime, runs the benchmark test in the `release`
Cargo profile, and prints one `BENCH ...` line per operation. It requires
OpenJDK 25 (`javac`/`java`) and `cargo` on `PATH` (inside `nix develop` in this
repository). The benchmark test is marked `#[ignore]` so normal `cargo test` /
`./scripts/verify.sh` runs are not slowed by timing runs.

## Measured baseline

Environment: OpenJDK 25.0.5.1, `cargo` 1.100.1 (`release` profile), Nix dev
shell. All times below are the medians printed by the run; Java times are
measured inside `HeadlessDriver` around the Java-side mount / event dispatch and
`Dom.flush()` path, excluding process IPC and Rust-side processing.

### 1,000-row list mount and update

| Metric | Raw value | Human-readable |
|---|---:|---:|
| Initial mount — Java mount + signal flush | 40,913,354 ns | 40.91 ms |
| Initial mount — FFI command buffer | 261,748 bytes (15,045 commands) | 255.6 KiB |
| Initial mount — Rust command decode (hex/pipe excluded) | 754,915 ns | 0.75 ms |
| Initial mount — Rust `DomArena::apply_command` | 2,802,385 ns | 2.80 ms |
| Initial mount — GPUI style resolution (uncached, 3,008 elements) | 503,347 ns | 0.50 ms |
| Initial mount — GPUI cached style frame pass (populates cache) | 2,750,074 ns | 2.75 ms |
| Single-row update — Java event dispatch + signal flush | 1,262,173 ns | 1.26 ms |
| Single-row update — FFI command buffer | 32 bytes | 32 B |
| Single-row update — Rust command decode | 1,467 ns | 1.47 µs |
| Single-row update — Rust `DomArena::apply_command` | 1,466 ns | 1.47 µs |
| Single-row update — GPUI cached style frame pass | 580,033 ns | 0.58 ms |

### 1,000-row list mutation latency

| Operation | Java dispatch/flush | FFI buffer | Commands | Rust `DomArena` apply |
|---|---:|---:|---:|---:|
| Reverse | 2,224,378 ns (2.22 ms) | 24,888 B | 2,000 | 679,137 ns (0.68 ms) |
| Filter apply (`1000 → 111` rows) | 2,016,181 ns (2.02 ms) | 5,678 B | — | 1,034,700 ns (1.03 ms) |
| Filter clear (`111 → 1000` rows) | 5,093,531 ns (5.09 ms) | 233,167 B | — | 1,778,231 ns (1.78 ms) |
| Append one row | 620,262 ns (0.62 ms) | 283 B | — | 5,099 ns (5.10 µs) |

### Incremental rebuild / hot-reload path (`examples/workbench`)

| Phase | Median |
|---|---:|
| `jui compile examples/workbench` (parse + codegen → Java) | 8,914 µs (8.91 ms) |
| `javac --release 25` (all generated + app Java sources) | 1,017,384 µs (1.017 s) |
| Total incremental rebuild (`jui compile` + `javac`) | 1,026,345 µs (1.026 s) |

## Notes on methodology and findings

- `Java signal flush time` is the Java-side elapsed time reported by
  `HeadlessDriver` (`TIMING` / `TIMING_MOUNT`): mount wraps
  `Dom.mountTracked(...) + Dom.flush() + drainDispatched`; events wrap
  `EventRegistry.dispatch(...) + Dom.flush() + drainDispatched`.
- `FFI command buffer` is the sum of raw little-endian binary batches emitted by
  the Java command buffer for that operation (before hex transport encoding).
- Rust decode/apply times are measured by decoding those batches with
  `jui_gpui::protocol::decode_commands` and applying them to a persistent
  `DomArena` shadow of the live session.
- GPUI style resolution is measured over all element nodes: `uncached` calls
  `resolve_element_style_with_state` per element; `cached frame` calls
  `DomArena::resolve_node_style` (cache lookup / invalidation path).
- Run-to-run numbers vary slightly with JVM warm-up and host load; the relative
  shape is stable across repeated runs.

### Evidence-backed Stage 4 follow-up recommendations

1. **Incremental `javac` / dev rebuild is by far the largest hot-reload cost.**
   `jui compile` is only ~8.9 ms, while `javac` is ~1.017 s (99.1% of the ~1.026 s
   rebuild). A persistent compiler / incremental Java compilation path (or
   compiling only changed components) should be prioritized before speculative
   compiler optimizations.
2. **Virtualized list component is the highest-leverage runtime optimization.**
   Mounting 1,000 rows produces 15,045 commands (261,748 B) and ~40.9 ms of Java
   time; filter-clear (recreating 1,000 rows) emits 233,167 B / 5.09 ms Java +
   1.78 ms Rust apply. A virtualized/scroll-windowed list or bulk range
   insert/remove protocol would remove O(rows) DOM work for large lists.
3. **Keyed reverse currently emits 2,000 commands (24,888 B) for 1,000 rows.**
   Each row is moved with `INSERT_BEFORE` during reconciliation. A batched
   reorder operation or range move would cut both Java flush (2.22 ms) and Rust
   apply (0.68 ms) costs.
4. **Single-row updates are cheap on the FFI/Rust side (32 B, 1.47 µs apply), but
   Java flush is ~1.26 ms vs ~0.62 ms append.** The filter derived recomputes
   over the 1,000-row `ReactiveList` because the collection exposes a coarse
   version signal; finer-grained per-item/per-index collection signals (signal
   v2 arrays/bitmasks) are a plausible follow-up if profiling confirms derived
   recomputation dominates, but FFI/Rust apply are not the bottleneck.
5. **GPUI style resolution is sub-ms/few-ms for 3,008 elements** (0.50 ms
   uncached full pass, 0.58 ms cached frame after a single-row update; 2.75 ms
   first cached pass on mount). CSS combinator / `:where()` or Map/bitmask
   style-cache rewrites should not be prioritized ahead of list virtualization
   and rebuild latency without further profiling.
6. **Compiler `Memoizer` / native animations** have no baseline evidence as
   bottlenecks in this workload; defer until the above items are addressed.
