#!/usr/bin/env bash
# Single verification entry point: builds javac --release 25 runtime/test classes,
# runs dev.jui.RuntimeTest, and runs the Rust workspace test suite (including E2E).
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
runtime_test_src="java/jui-runtime/src/test/java"
runtime_classes="java/jui-runtime/build/classes"
runtime_test_classes="java/jui-runtime/build/test-classes"

mkdir -p "$runtime_classes" "$runtime_test_classes"

mapfile -t main_sources < <(find "$runtime_src" -name '*.java' -print | sort)
mapfile -t test_sources < <(find "$runtime_test_src" -name '*.java' -print | sort)

if [ "${#main_sources[@]}" -eq 0 ] || [ "${#test_sources[@]}" -eq 0 ]; then
    echo "error: could not locate jui-runtime Java sources under $runtime_src / $runtime_test_src" >&2
    exit 1
fi

javac --release 25 -d "$runtime_classes" "${main_sources[@]}"
javac --release 25 -cp "$runtime_classes" -d "$runtime_test_classes" "${test_sources[@]}"

java -cp "$runtime_classes:$runtime_test_classes" dev.jui.RuntimeTest
cargo test
