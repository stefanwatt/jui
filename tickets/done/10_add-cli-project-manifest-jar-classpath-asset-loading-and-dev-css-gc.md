# Add CLI project manifest, JAR classpath, asset loading, and dev CSS GC

**Size:** M

## Description

Right now `crates/jui-cli/src/main.rs` shells out to `javac` with only `--runtime-cp`, giving JUI applications no way to depend on external Java libraries (JSON, SQLite JDBC, HTTP clients, utilities) or load static assets (`<img>`, `<svg>`). Additionally, `jui dev` leaks stale scoped `CssRule` entries in `DomArena` every time `<style>` changes its scope hash.

### Scope

1. **Optional `jui.toml` project manifest & CLI flags (`crates/jui-cli`)**:
   - Support an optional `jui.toml` in the project directory (while keeping zero-config single-folder `jui run examples/counter` working!):
     ```toml
     [app]
     name = "My App"
     entry = "App.jui"
     width = 1024
     height = 720
     assets = "assets"

     [java]
     classpath = ["libs/*.jar"]
     ```
   - Add `--cp <PATH[:PATH...]>` (repeatable or path-separator-delimited, supporting glob `libs/*.jar`) and `--assets <DIR>` flags to `jui compile`, `jui run`, and `jui dev` (CLI flags override/extend `jui.toml`).
   - Pass resolved classpath entries to both `javac` and `java` (including `DevRunner`'s `URLClassLoader` so hot reload sees project JARs cleanly without reloading them on every generation, or loading them via the parent classpath!).
2. **LSP classpath parity (`crates/jui-lsp`)**:
   - Read `jui.toml` (when present in workspace root) in `crates/jui-lsp/src/diagnostics.rs` (background `javac`) and `crates/jui-lsp/src/jdtls.rs` (`.classpath` / `jdtls` project configuration) so third-party JAR imports resolve with full completions, hover, and zero red squiggles in the editor.
3. **Static asset resolution (`crates/jui-gpui` & `jui-cli`)**:
   - Pass resolved assets root directory to `jui-gpui` (e.g., via env var `JUI_ASSETS_DIR` or system property / FFI option) so `<img src="icons/logo.png" />` and `<svg src="icons/check.svg" />` resolve cleanly in both `jui run` and `jui dev`.
4. **Fix `jui dev` CSS rule leak (`DevRunner.java` & `crates/jui-gpui`)**:
   - In `DevSession.reload(...)`, emit `Dom.clearCssRules()` (`OP_CLEAR_CSS_RULES` from #3) right after disposing the old app tree and before mounting the new generation (and preserve error overlay inline styles which don't depend on registered CSS rules).
   - Verify that editing `<style>` 20 times in `jui dev` leaves `DomArena.css_rules().len()` bounded to the current generation's rules only.

### Acceptance Criteria

- A sample project with a local `.jar` in `libs/` and `jui.toml` compiles via `jui compile`, runs via `jui run`, hot-reloads via `jui dev`, and passes `jui-lsp` diagnostics without errors.
- `DevSession` reload test verifies `OP_CLEAR_CSS_RULES` is emitted before remounting and `DomArena.css_rules()` does not grow across repeated style edits.
- Zero-config `jui run examples/counter` and `jui dev examples/counter` continue working with no `jui.toml`.

## Notes

- Depends on #3 (`OP_CLEAR_CSS_RULES`).
- Unblocks #13 (dogfood desktop app with real Java library dependency + icons/images).

### Implementation (code-review)

- Added shared `jui.toml` manifest parsing + classpath glob expansion + asset-root resolution in `crates/jui-lsp/src/manifest.rs` (used by both CLI and LSP):
  - `[app]` `name`, `entry`, `width`, `height`, `assets`; `[java]` `classpath` (supports `*`/`?` globs such as `libs/*.jar`).
  - Optional manifest keeps zero-config `examples/counter` unchanged.
- CLI (`crates/jui-cli/src/main.rs`): added `--cp <PATH[:PATH...]>` (repeatable, path-separator-delimited, glob-aware) and `--assets <DIR>` to `compile`, `run`, and `dev`; CLI flags extend/override manifest values; classpath passed to `javac`, `java`, and the DevRunner parent classpath; `JUI_ASSETS_DIR` passed to both `run` and `dev`.
- LSP classpath parity (`crates/jui-lsp`): `diagnostics.rs` background `javac` and `jdtls.rs` `.classpath` now include manifest JAR entries; `analysis.rs` recognizes `jui.toml` project roots.
- Static assets (`crates/jui-gpui/src/assets.rs`): added `assets_root()`, `resolve_asset_path()`, `resolve_asset_path_with_root()` reading `JUI_ASSETS_DIR`.
- Dev CSS GC (`DevRunner.java`): `DevSession.reload()` and `mountComponent()` emit `Dom.clearCssRules()` after disposing the old tree and before mounting the new generation; error overlay inline styles are unaffected.
- Tests: manifest parsing/glob expansion, CLI manifest JAR dev-generation build, zero-config counter compile, LSP jar diagnostics + `.classpath` XML, `resolve_asset_path`, `DomArena` 20-generation CSS rule bound, and 20x `DevSession.reload` `OP_CLEAR_CSS_RULES` ordering/bounded CSS rules.
- Verification: Java runtime build + `dev.jui.RuntimeTest` = 17 passed, 0 failed; `cargo test --offline` = all workspace suites passed, 0 failed.
