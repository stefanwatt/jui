# Reduce jui dev incremental javac rebuild latency

**Size:** M

## Description

Performance baseline measurements (#13, BENCHMARKS.md) show that on examples/workbench, jui compile takes ~8.8 ms while spawning javac --release 25 takes ~996 ms (99.1% of the ~1,005 ms total hot-reload rebuild).

Scope:
- Investigate and implement a faster incremental Java compilation path for jui dev (e.g., keeping a persistent JVM ToolProvider.getSystemJavaCompiler() worker alive inside the dev runner and/or recompiling only changed .jui/.java units instead of cold-starting javac on every save).
- Measure before/after incremental rebuild latency via scripts/bench.sh and target sub-200 ms hot reloads for single-file edits.
- Ensure error diagnostics, classpath JAR resolution, and clean rebuild fallback on structural/API changes remain rock-solid.

## Notes

