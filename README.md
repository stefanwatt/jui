# JUI — Svelte-inspired Fine-Grained Reactive Java GUI on GPUI

A prototype desktop GUI framework where you write Svelte 5-style single-file components (`.jui`) with **Java** logic, scoped `<style>` CSS + Tailwind utility classes, compiled by a custom **Rust + Tree-sitter** compiler into fine-grained reactive **Java 25**, rendered natively via **FFM (Panama)** on **Zed's GPUI (`0.3.0`)**.

## Architecture

- **`tree-sitter-jui/`** — Custom Tree-sitter grammar (`grammar.js` + `src/scanner.c` for balanced Java `{ ... }` expressions), corpus tests, editor highlights/injections, and Rust crate.
- **`crates/jui-compiler/`** — Rust compiler parsing `.jui` (`tree-sitter-jui`), `<script>` (`tree-sitter-java`), and `<style>` (`tree-sitter-css`), rewriting `$state`/`$derived`/`$effect`/`$prop` runes with local-shadowing awareness, scoping CSS rules, and emitting fine-grained reactive `.java` source files.
- **`crates/jui-cli/`** — CLI (`jui compile`, `jui run`) that compiles `.jui` -> `.java` -> `javac` (with `// @src` error line mapping) -> runs OpenJDK 25 against `libjui_gpui.so`.
- **`crates/jui-gpui/`** — Rust `cdylib` (`libjui_gpui.so`) hosting GPUI `0.3.0`, a retained `DomArena`, Tailwind + scoped CSS/`:hover` style resolver, focusable single-line `<input>`, and re-entrancy-safe C ABI.
- **`java/jui-runtime/`** — Zero-dependency Java 25 runtime (`dev.jui.signal`, `dev.jui.dom`, `dev.jui.ffi`, `dev.jui.component`, `dev.jui.App`) with push-pull diamond-glitch-free signals, keyed `{#each}` reconciliation, and FFM bindings.
- **`examples/counter/`** — Interactive Counter + Reactive Task List (`App.jui` + `TodoRow.jui`).

## Quick Start (NixOS / Nix)

```bash
cd /home/stefan/Projects/jui
nix develop
```

Inside the dev shell:

```bash
# 1. Build Java 25 runtime (already built in java/jui-runtime/build/classes)
javac --release 25 -d java/jui-runtime/build/classes $(find java/jui-runtime/src/main/java -name '*.java')

# 2. Build Rust workspace (GPUI cdylib + compiler + CLI)
cargo build

# 3. Run the interactive GPUI desktop prototype (one-shot or live hot reload)!
./target/debug/jui dev examples/counter --title "JUI Counter Demo" --width 900 --height 650
# Or one-shot:
# ./target/debug/jui run examples/counter --title "JUI Counter Demo" --width 900 --height 650
```

## Running Tests

Single verification command (inside `nix develop`, or with OpenJDK 25 `javac`/`java` and `cargo` on `PATH`):

```bash
./scripts/verify.sh
```

This rebuilds the Java 25 runtime and test classes, runs `dev.jui.RuntimeTest`, and runs the Rust workspace tests (including the headless E2E suite in `crates/jui-cli/tests/e2e_tests.rs`). The E2E harness compiles `java/jui-runtime` + its headless driver into a temporary directory with `javac --release 25`, so it works from a fresh checkout without a display server and fails with an explicit message if `javac`/`java` is missing.

Individual commands:

```bash
# Rust workspace tests (tree-sitter-jui, jui-compiler, jui-cli, jui-gpui, including E2E)
nix develop --command cargo test

# Tree-sitter grammar corpus tests
cd tree-sitter-jui && tree-sitter test

# Java 25 runtime unit tests
nix develop --command java -cp java/jui-runtime/build/classes:java/jui-runtime/build/test-classes dev.jui.RuntimeTest
```
