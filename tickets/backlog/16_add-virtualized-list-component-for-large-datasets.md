# Add virtualized list component for large datasets

**Size:** M

## Description

Performance baseline measurements (#13, BENCHMARKS.md) show that mounting 1,000 rows emits 15,045 FFI commands (261.7 KiB, 42.3 ms cold Java mount + 2.84 ms Rust DomArena apply) and clearing a filter back to 1,000 rows emits 13,447 commands (233.2 KiB, 2.79 ms Java + 1.50 ms Rust apply).

Scope:
- Expose scroll viewport offset/height feedback from jui-gpui ScrollHandle containers (e.g., EVENT_SCROLL with scrollTop/viewportHeight payload).
- Build a reusable virtualized/windowed list component (e.g., VirtualList<T>) using typed {#snippet} rows and fixed or estimated row heights so only visible rows + overscan are mounted in the DOM.
- Adopt VirtualList in examples/workbench (or add a 10,000-row benchmark fixture) and record before/after mount and filter-clear FFI byte/command reductions in BENCHMARKS.md.

## Notes

