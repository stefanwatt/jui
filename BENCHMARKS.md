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
shell. Initial mount is a single cold-JVM measurement (`cold_jvm=true`);
all mutation metrics are medians of 7 timed iterations after JVM warmup (25
warmups for `update_one`, 6 for `reverse`, 4 filter/clear pairs, 10 for
`append`), and incremental rebuild is the median of 5 iterations after 1 warmup.
Java times are measured inside `HeadlessDriver` around the Java-side mount /
event dispatch and `Dom.flush()` path, excluding process IPC and Rust-side
processing.

### 1,000-row list mount and update

| Metric | Raw value | Human-readable |
|---|---:|---:|
| Initial mount (cold JVM) — Java mount + signal flush | 42,291,040 ns | 42.29 ms |
| Initial mount — FFI command buffer | 261,748 bytes (15,045 commands) | 255.6 KiB |
| Initial mount — Rust command decode (hex/pipe excluded) | 901,513 ns | 0.90 ms |
| Initial mount — Rust `DomArena::apply_command` | 2,836,188 ns | 2.84 ms |
| Initial mount — GPUI style resolution (uncached, 3,008 elements) | 578,635 ns | 0.58 ms |
| Initial mount — GPUI cached style frame pass (cold cache populate) | 2,882,772 ns | 2.88 ms |
| Initial mount — GPUI cached style frame pass (warm cache hits) | 465,073 ns | 0.47 ms |
| Single-row update — Java event dispatch + signal flush | 674,388 ns | 0.67 ms |
| Single-row update — FFI command buffer | 33 bytes (2 commands) | 33 B |
| Single-row update — Rust command decode | 1,885 ns | 1.89 µs |
| Single-row update — Rust `DomArena::apply_command` | 1,397 ns | 1.40 µs |
| Single-row update — GPUI cached style frame pass (3,008 elements) | 438,395 ns | 0.44 ms |

### 1,000-row list mutation latency (warmed JVM, 7-sample medians)

| Operation | Java dispatch/flush | FFI buffer | Commands | Rust `DomArena` apply |
|---|---:|---:|---:|---:|
| Reverse | 1,606,351 ns (1.61 ms) | 24,888 B | 2,000 (`999 INSERT_BEFORE`, `1,001 SET_TEXT`) | 553,423 ns (0.55 ms) |
| Filter apply (`1000 → 111` rows) | 1,721,659 ns (1.72 ms) | 5,678 B | 1,001 | 1,193,799 ns (1.19 ms) |
| Filter clear (`111 → 1000` rows) | 2,785,902 ns (2.79 ms) | 233,167 B | 13,447 | 1,498,447 ns (1.50 ms) |
| Append one row | 224,750 ns (0.22 ms) | 283 B | 16 | 4,609 ns (4.61 µs) |

### Incremental rebuild / hot-reload path (`examples/workbench`)

| Phase | Median (5 samples) |
|---|---:|
| `jui compile examples/workbench` (parse + codegen → Java) | 8,789 µs (8.79 ms) |
| `javac --release 25` (all generated + app Java sources) | 995,848 µs (0.996 s) |
| Total incremental rebuild (`jui compile` + `javac`) | 1,004,627 µs (1.005 s) |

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
- GPUI style resolution is measured over all 3,008 element nodes: `uncached`
  calls `resolve_element_style_with_state` per element; `cached` calls
  `DomArena::resolve_node_style`.
- **Performance bug caught & fixed during baseline review:** `DomArena::resolve_node_style`
  previously cloned `el.tag`, `el.classes`, and inline `style` before checking
  the cache, making 100% cache hits slower than uncached resolution (0.58 ms vs
  0.50 ms). Eliminating those heap clones dropped warm cached frame passes to
  ~0.44–0.47 ms (~24% faster than uncached 0.58 ms). Cold cache population
  (2.88 ms) reflects initial `HashMap` growth and ~1 KiB `ResolvedStyle` copies.
- Run-to-run numbers vary slightly with host load; the relative shape is stable
  across repeated runs.

### Evidence-backed Stage 4 backlog tickets & priorities

1. **Incremental `javac` / dev rebuild latency (`#15`, highest hot-reload leverage).**
   `jui compile` is ~8.8 ms, while spawning `javac --release 25` is ~996 ms
   (99.1% of the ~1.005 s total rebuild). A persistent `JavaCompiler` worker or
   incremental compilation path is the clearest DX win.
2. **Virtualized list component (`#16`, highest runtime leverage for large lists).**
   Mounting 1,000 rows produces 15,045 commands (261.7 KiB, 42.3 ms cold Java +
   2.84 ms Rust apply); filter-clear recreates 889 rows (13,447 commands,
   233.2 KiB, 2.79 ms Java + 1.50 ms Rust apply). A scroll-windowed `VirtualList`
   eliminates $O(\text{rows})$ DOM work for large datasets.
3. **Programmatic focus protocol & `Element.focus()` (`#14`, dogfooding gap).**
   Building `examples/workbench` revealed that global shortcuts like `Ctrl+K`
   cannot move native GPUI keyboard focus to a `bind:this` `<input>` element
   without an `OP_FOCUS_NODE` protocol command and `Element.focus()`.
4. **Keyed reverse (`999 INSERT_BEFORE + 1,001 SET_TEXT`, 24.9 KiB, 1.61 ms Java + 0.55 ms Rust).**
   Of the 2,000 commands emitted on reverse, 999 are `INSERT_BEFORE` DOM moves
   and 1,001 are reactive `SET_TEXT` updates (1,000 row index `{i}` labels + 1
   revision counter). Reordering is already well under 2.2 ms end-to-end; a
   batched reorder opcode is low priority compared to `#14`–`#16`.
5. **Single-row updates are fast end-to-end** (0.67 ms Java, 33 B / 2 commands,
   1.40 µs Rust apply, 0.44 ms cached style pass). The gap vs append (0.22 ms)
   is the filter `$derived` scanning the 1,000-row `ReactiveList`; defer signal
   v2 / compiler `Memoizer` / native animations until `#14`–`#16` land.
