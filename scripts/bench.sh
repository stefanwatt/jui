#!/usr/bin/env bash
# Repeatable performance baseline:
#   - 1,000-row list mount / single-row update / reverse / filter / append
#   - Java signal flush time (reported by HeadlessDriver), FFI command bytes,
#     Rust command decode + DomArena apply time, GPUI style resolution time
#   - incremental `jui compile` + `javac` rebuild latency for examples/workbench
set -euo pipefail

cd "$(dirname "$0")/.."

require_tool() {
    if ! command -v "$1" >/dev/null 2>&1; then
        echo "error: required tool '$1' was not found on PATH." >&2
        echo "       Install OpenJDK 25 (for '$1') and Rust, or run this script inside 'nix develop'." >&2
        exit 1
    fi
}

require_tool javac
require_tool java
require_tool cargo

runtime_src="java/jui-runtime/src/main/java"
runtime_classes="java/jui-runtime/build/classes"
mkdir -p "$runtime_classes"
mapfile -t runtime_sources < <(find "$runtime_src" -name '*.java' -print | sort)
javac --release 25 -d "$runtime_classes" "${runtime_sources[@]}" >/dev/null

if [ ! -f "examples/workbench/libs/workbench-json.jar" ]; then
    ./scripts/build_workbench_lib.sh >/dev/null
fi

cargo test --release -p jui-cli --test bench_tests benchmark_1000_row_list_baseline -- \
    --ignored --nocapture --test-threads=1
