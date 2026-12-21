# Implement class/style directives, #key block, and #each else clause

**Size:** M

## Description

Add the highest-value template ergonomics missing from v0.1 (`class:`, `style:`, `{#key}`, and `{#each ...}{:else}`) across the entire vertical slice: `tree-sitter-jui`, `jui-compiler`, `java/jui-runtime`, and `jui-lsp` in lockstep.

### Scope

1. **Grammar (`tree-sitter-jui/grammar.js` & `src/scanner.c`)**:
   - `attribute_name` already accepts `:` (`class:active`, `style:color`), OR parse directive attributes cleanly; support shorthand `class:active` (no `={...}` -> implicitly `class:active={active}`) and `style:color` (`style:color={color}`) alongside explicit `class:active={expr}` / `style:color={expr}` / `style:color="red"`.
   - Add `key_block` (`{#key <raw_expression>} ... {/key}`).
   - Extend `each_block` with optional `else_clause` (`{#each items as item, i (key)} ... {:else} ... {/each}`).
   - Regenerate `tree-sitter-jui` parser and add corpus tests in `tree-sitter-jui/test/corpus/`.
2. **Compiler (`crates/jui-compiler`) & Runtime (`java/jui-runtime`)**:
   - **`class:` directives**:
     - Combine static `class="..."` (or dynamic `class={expr}`), all `class:name={cond}` directives, and component `scope_class` into a single reactive `Signal.renderEffect` calling `el.setClass(...)` (avoiding duplicate classes and trimming whitespace cleanly).
     - Shorthand `class:foo` reads local/state/derived/prop identifier `foo` (rewritten via `rewrite_expression`).
   - **`style:` directives**:
     - Combine static `style="..."` (or dynamic `style={expr}`) and all `style:prop={val}` directives into a single `el.setAttr("style", ...)` call (or `el.removeAttr("style")` if empty).
     - Omit any `style:prop={val}` entry whose evaluated value is `null` (so `style:color={isActive ? "#fff" : null}` cleanly removes the override).
   - **`{#key expr}...{/key}`**:
     - Add `Dom.mountKey(Element parent, Node anchor, Supplier<Object> keySupplier, BiConsumer<Element, Node> body)`.
     - Disposes previous branch `Owner` + DOM nodes and remounts `body` whenever `!Objects.equals(prevKey, nextKey)` (always mounts on initial run).
   - **`{#each ...}{:else}...{/each}`**:
     - Add overload `Dom.mountEach(parent, anchor, items, keyFn, factory, BiConsumer<Element, Node> elseBranch)`.
     - When `nextItems.isEmpty()`, dispose all item entries and mount `elseBranch` inside its own `Owner` + `MountRegion`; when list becomes non-empty, dispose `elseBranch` before mounting items.
     - Fail loudly in dev mode (or log a clear warning/exception configurable via system property) instead of silently masking duplicate explicit keys with `DuplicateKey` when a key expression was explicitly provided.
3. **LSP Lockstep (`crates/jui-lsp`)**:
   - `shadow.rs`: project `class:foo={cond}` / shorthand `class:foo` as `boolean __cN = (cond);`, `style:prop={val}` as `Object __sN = (val);`, `{#key expr}` as `{ Object __kN = (expr); ... }`, and `{#each}{:else}` body inside `__jui_template__()`.
   - `analysis.rs`, `features.rs`, `diagnostics.rs`: update AST walks so component prop diagnostics, block directive completions (`{#key `, `{:else}` inside `#each`), and cursor context detection work without false positives.

### Acceptance Criteria

- E2E tests (#1) verify `class:active={cond}`, shorthand `class:active`, `style:color={nullableExpr}`, `{#key id}` tearing down and remounting inner state/DOM on key change, and `{#each}{:else}` toggling between empty state and items cleanly.
- `tree-sitter-jui` corpus tests pass (`cargo test` in `tree-sitter-jui`).
- `jui-lsp` tests verify zero false diagnostics and working completions/hover inside `class:`, `style:`, `{#key}`, and `{#each}{:else}`.

## Notes

- Depends on #1 (E2E harness) and #3 (`removeAttr` / diff caches).

## Implementation summary

- Grammar: added `key_block` (`{#key expr}...{/key}`), optional `else_clause` on `each_block`, directive attribute corpus coverage, regenerated parser, updated highlight query.
- Compiler/runtime: `class:` and `style:` directives (explicit, static style, shorthand) compile into single reactive render effects with dedupe/trimming and null style omission; added `Dom.mountKey` teardown/remount; added `Dom.mountEach(..., elseBranch)` with else `Owner`/`MountRegion` handling, compiler `null` keyFn for implicit keys, and configurable duplicate explicit-key warning/strict failure (`jui.duplicateKeyMode`, `jui.strictKeys`).
- LSP: shadow projection/mapping for `class:` (`boolean __cN`), `style:` (`Object __sN`), `{#key}` (`Object __kN` block), and each `{:else}` body; AST walks, diagnostics, cursor contexts, completions, and hover updated with tests.
- Tests: added grammar corpus tests, compiler tests, RuntimeTest coverage (mountKey, each else, strict duplicate keys), LSP unit tests, and E2E fixtures for class/style directives, key remount/reset, and each else toggling.
- Verification: `tree-sitter test` 14/14, `cargo test` in `tree-sitter-jui` 4/4, `dev.jui.RuntimeTest` 25/25, `./scripts/verify.sh` exit 0 (all Rust tests/E2E/LSP passed).
