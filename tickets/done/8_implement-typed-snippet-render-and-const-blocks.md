# Implement typed #snippet/@render and @const blocks

**Size:** M

## Description

Replace the rigid single-`<slot />` model with Svelte-5-style typed snippets (`{#snippet}` / `{@render}`) and block-scoped computed values (`{@const}`), engineered cleanly for Java's static generics and `jdtls` shadow projection.

### Scope

1. **Runtime interfaces (`java/jui-runtime/src/main/java/dev/jui/component/`)**:
   - Keep `Slot` (functional interface `void mount(Element parent, Node anchor)`) and define:
     - `Snippet0 extends Slot` (zero-arg snippet; fully compatible with existing `children(Slot)` props!)
     - `Snippet1<A>`: `void mount(Element parent, Node anchor, Supplier<A> a)`
     - `Snippet2<A, B>`: `void mount(Element parent, Node anchor, Supplier<A> a, Supplier<B> b)`
     - `Snippet3<A, B, C>` and `Snippet4<A, B, C, D>`
   - Add `Dom.mountRender(Element parent, Node anchor, Supplier<Runnable> mounter)` (or `Dom.mountDynamic(parent, anchor, Supplier<Slot> resolved)`): tracks the snippet reference reactively and disposes/remounts cleanly whenever the snippet identity changes or toggles between `null` and non-null (for `{@render header?.()}`).
2. **Grammar (`tree-sitter-jui/grammar.js` & `src/scanner.c`)**:
   - Add `snippet_block`:
     - `snippet_start`: `{#snippet` `name: identifier` `(` optional typed parameter list `Type name, ...` `)` `}`
     - body nodes
     - `snippet_end`: `{/snippet}`
   - Add `render_tag`:
     - `{@render` `callee: <expr>` optional `?.` `(` optional comma-separated argument expressions `)` `}`
     - Parsing `?.` explicitly in `tree-sitter-jui` avoids handing invalid Java `?.` syntax to `tree-sitter-java`!
   - Add `const_tag`:
     - `{@const` `type: (var | JavaType)` `name: identifier` `=` `expr: <raw_expression>` optional `;` `}`
   - Regenerate parser and add corpus tests in `tree-sitter-jui/test/corpus/`.
3. **Compiler (`crates/jui-compiler`)**:
   - **`{#snippet name(Task item, int i)}...{/snippet}`**:
     - Auto-box primitive parameter types when emitting the `SnippetN<Boxed1, Boxed2>` type (`int` -> `Integer`).
     - Rewrite reads of snippet params (`item`, `i`) inside the snippet body to `__snip_item.get()`, `__snip_i.get()` (respecting Java local shadowing).
     - Top-level snippets compile to local variables/fields visible in the component's template scope (passable to child components via `<List row={row} />`).
     - **Implicit component snippet props**: `{#snippet header()}...{/snippet}` placed as a direct child of `<Card>...</Card>` automatically emits `.header((__p, __a) -> { ... })` on `Card.Props` (and non-snippet sibling children still compile into `.children(...)`).
   - **`{@render expr(arg1, arg2)}` & `{@render expr?.(arg1, arg2)}`**:
     - Emit an anchor + reactive block (`Dom.mountRender`) evaluating `expr` so swapping snippet props re-mounts cleanly, passing reactive thunks `() -> (arg1), () -> (arg2)` to `mount(p, a, ...)`.
     - With `?.`, a `null` snippet renders nothing without throwing NPE; without `?.`, null throws a clear NPE/error.
     - Keep `<slot />` working as sugar for `{@render children?.()}` so existing components remain backward-compatible.
   - **`{@const var total = count * 2}` / `{@const int total = count * 2}`**:
     - Valid inside `{#if}`, `{#each}`, `{#key}`, `{#snippet}`, or component children.
     - Emits `var __const_total = Signal.derived(() -> (count * 2));` (or `Derived<BoxedType>` when explicit type is given) and binds `total` in `RewriteEnv` so subsequent markup/expressions in that block read `__const_total.get()`.
4. **LSP Lockstep (`crates/jui-lsp`)**:
   - `shadow.rs`:
     - Project `{#snippet row(Task item, int i)}` into a local typed helper / lambda in `__jui_template__()` (or component method) with exact `SpanMap`s on param types, param names, and body expressions so `jdtls` provides full dot-completions (`item.`) inside snippets!
     - Project `{@render row(task, i)}` / `{@render header?.(task)}` into valid Java calls (emitting `if (header != null) ...` for `?.` so `jdtls` sees zero syntax errors and still checks argument types!).
     - Project `{@const ...}` as `final var name = (expr);` (or `final Type name = (expr);`) inside the enclosing block.
   - `diagnostics.rs`: recognize implicit child `{#snippet foo()}` blocks inside `<Comp>` as satisfying sibling prop `foo`!
   - `features.rs`: add block completions for `{#snippet `, `{@render `, `{@const `.

### Acceptance Criteria

- E2E tests verify:
  - Reusable `ListView` component accepting `Snippet2<Task, Integer> row = $prop();` and optional `Snippet0 header = $prop(null);` rendered via `{@render header?.()}` and `{@render row(item, i)}`.
  - Reactive updates to `item` / `i` inside an `{#each}` update the rendered snippet DOM in place without remounting the snippet.
  - Implicit child snippet `<Card>{#snippet header()}...{/snippet}<p>Body</p></Card>` passes both `.header(...)` and `.children(...)`.
  - `{@const var label = task.title().toUpperCase()}` updates reactively inside `{#each}`.
- `tree-sitter-jui` corpus tests and `jui-lsp` shadow/diagnostics tests pass with zero false errors.

## Notes

- Depends on #1 (E2E harness) and #2 (render effects).
- Unblocks #11 (`<jui:boundary>` uses `{#snippet failed(Throwable err, Runnable reset)}`).

## Notes

Implemented typed snippets, render tags, and `@const` blocks end-to-end:

- Runtime: added `Snippet0`..`Snippet4` functional interfaces and `Dom.mountRender`
  (reactive snippet identity tracking with optional/null handling, clean dispose/remount,
  and in-place reactive argument suppliers). Added runtime imports to compiler + shadow.
- Grammar: added `snippet_block`/`snippet_param`/typed params, `render_tag` with optional `?.`
  and comma-separated args, and `const_tag`; added scanner modes for callee/args/const expr;
  regenerated parser and added corpus tests (`tree-sitter-jui/test/corpus/snippets.txt`).
- Compiler: snippet blocks compile to typed `SnippetN<Boxed...>` lambdas with reactive
  `__snip_x.get()` param reads, hoisted top-level snippets, implicit component child snippet
  props (`.header(...)`) alongside `.children(...)`, `{@render}` anchors + `Dom.mountRender`
  with reactive thunks/optional `?.`, and `{@const}` -> `Signal.derived` bindings inside all
  block/branch/snippet/component-children scopes.
- LSP: shadow projection for snippets (typed param locals with exact spans), render tags
  (valid Java `.mount(...)` calls, `if (callee != null)` for `?.`), and `final ... = (expr);`
  consts; diagnostics accept implicit child snippets as props; block completions added.
- Tests: added RuntimeTest coverage, compiler tests, jui-lsp shadow/diagnostics/features tests,
  and E2E test `inline_fixture_typed_snippets_render_and_const_blocks` covering reusable
  `ListView` (`Snippet2<Task,Integer> row` + optional `Snippet0 header`), reactive item/index
  updates without snippet remount, implicit child `{#snippet header()}` + body children, and
  reactive `{@const}` inside `{#each}`.

Verification: `(cd tree-sitter-jui && tree-sitter test && cargo test)` passed (17/17 corpus,
4/4 Rust grammar tests); `./scripts/verify.sh` passed (RuntimeTest 33/33 and full Rust workspace
test suite incl. E2E).
