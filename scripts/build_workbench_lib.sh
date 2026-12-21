#!/usr/bin/env bash
# Builds examples/workbench/libs/workbench-json.jar from its committed source text.
set -euo pipefail

cd "$(dirname "$0")/.."

src="examples/workbench/libs/JsonCodec.java.txt"
out="examples/workbench/libs/workbench-json.jar"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

mkdir -p "$tmp/src/workbench/json" "$tmp/classes"
cp "$src" "$tmp/src/workbench/json/JsonCodec.java"
javac --release 25 -d "$tmp/classes" "$tmp/src/workbench/json/JsonCodec.java"
jar --create --file "$out" -C "$tmp/classes" .
echo "Built $out"
