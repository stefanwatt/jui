# Implement two-way bind directives and $bindable props

**Size:** M

## Description

Eliminate boilerplate like `value={draft} oninput={(e) -> draft = e.value()}` and enable reusable controlled form components via `bind:value`, `bind:checked`, `bind:this`, component `bind:prop={x}`, and the `$bindable()` rune—with full `jui-lsp` support in lockstep.

### Scope

1. **Runtime (`dev.jui.signal.Binding<T>`)**:
   - Create `public final class Binding<T> implements Supplier<T>`:
     - `public T get()`
     - `public void set(T value)`
     - `public T update(UnaryOperator<T> updater)`
     - `public static <T> Binding<T> of(Supplier<T> getter, Consumer<T> setter)`
     - `public static <T> Binding<T> ofState(State<T> state)`
     - `public static <T> Binding<T> local(T initial)` (backed by an internal `State<T>`, used when a `$bindable` prop is omitted by the parent)
     - `public static <T> Binding<T> fromReadOnly(Supplier<T> parentGetter, Supplier<T> fallback)` (when a parent passes a one-way `prop={expr}` without `bind:` to a `$bindable` prop, allow local overrides that reset when `parentGetter` changes—matching Svelte 5's unbound fallback behavior cleanly without requiring `ASSIGNED` on all `Derived`s).
2. **`$bindable()` rune (`crates/jui-compiler/src/script.rs`, `ast.rs`, `codegen.rs`)**:
   - Support `T x = $bindable();` and `T x = $bindable(defaultExpr);` in `<script>`.
   - Generate field `private final Binding<BoxedT> x;`.
   - Generate `Props` builder overloads for `x`:
     - `public Props x(Binding<BoxedT> binding)`
     - `public Props x(Supplier<BoxedT> supplier)` (wraps via `Binding.fromReadOnly(...)`)
     - `public Props x(BoxedT value)` (unless `BoxedT` is `Supplier` or `Binding`)
   - In `script.rs` rewriter: treat `bindable_fields` as both readable (`this.x.get()`) AND writable (`this.x.set(...)` / `this.x.update(...)`, including `+=`, `++`, `--`), just like `state_fields`.
3. **Element & component `bind:` directives (`crates/jui-compiler/src/codegen.rs`)**:
   - **`bind:value={target}`** (and shorthand `bind:value` -> `bind:value={value}`) on `<input>`, `<textarea>`, `<select>`:
     - Reject non-writable targets at compile time with a clear `CompileError` (target must be a `$state` field, `$bindable` field, or assignable field/expression).
     - Emit a `Signal.renderEffect` setting `"value"` from the getter (formatting `null` as `""`, and skipping redundant writes via #3's cache / native sync).
     - Register `onInput` (for `<input>`/`<textarea>`) or `onChange` (for `<select>`) calling the setter.
     - **Java primitive conversion**: inspect `ScriptIr` declared `java_type` for the target `$state`/`$bindable` field:
       - `String` -> pass `e.value()` directly
       - `int` / `Integer` -> parse safely via `Dom.parseIntOrKeep(...)` (ignore transient invalid edits like `""` or `"-"` instead of crashing)
       - `long` / `Long`, `double` / `Double` -> analogous safe parsers in `Dom`.
     - If the user also specifies an explicit `oninput` / `onchange` on the same element, compose both handlers (update binding first, then invoke user handler).
   - **`bind:checked={boolTarget}`** on `<input type="checkbox">`:
     - Syncs `"checked"` attribute (`"true"`/`"false"`) and wires `onChange` to update the boolean target (`Boolean.parseBoolean(e.value())`).
   - **`bind:this={elVar}`** on HTML elements:
     - Assigns the created `Element` into `elVar` on mount (works for both plain `Element` fields and `$state` `Element` fields) and resets it to `null` in `Signal.onCleanup(...)` on unmount.
   - **Component `<MyInput bind:value={draft} />`**:
     - Emits `.value(Binding.ofState(this.draft))` (when `draft` is a `$state` field), `.value(this.draft)` (when `draft` is a `$bindable` field), or `.value(Binding.of(() -> (expr), __v -> expr = __v))`.
4. **LSP Lockstep (`crates/jui-lsp`)**:
   - `shadow.rs`: add stub `private static <T> T $bindable() { return null; }` and `private static <T> T $bindable(T defaultValue) { return defaultValue; }`; project `bind:*={expr}` targets into `__jui_template__()` as type-checked assignments/reads.
   - `diagnostics.rs`: strip `bind:` prefix when validating sibling component prop names so `<MyInput bind:value={draft} />` validates against `MyInput`'s `value` prop instead of emitting an "Unknown prop `bind:value`" warning!
   - `features.rs`: add `bind:value`, `bind:checked`, `bind:this` completions and `$bindable` script completions.

### Acceptance Criteria

- E2E tests verify:
  - `<input bind:value={draft} />` updates `draft` on `EVENT_INPUT` and reflects programmatic `draft = ""` back to the native input.
  - `int qty = $state(1); <input bind:value={qty} />` parses valid integers and tolerates empty/partial text without throwing.
  - `<input type="checkbox" bind:checked={done} />` round-trips boolean state.
  - Parent `<CounterInput bind:value={count} />` mutating `value++` inside child updates parent `count` reactively, AND `<CounterInput />` (unbound) works using its `$bindable(0)` default.
  - `bind:this={el}` populates the reference on mount and nulls it on `{#if}` unmount.
- `jui-lsp` tests pass with zero false diagnostics on `$bindable` and `bind:*`.

## Notes

- Depends on #2 (effect phases + `onCleanup`) and #5 (native `<input>`, `<textarea>`, `<select>`, checkbox + `EVENT_CHANGE`).

## Implementation Summary

- **Runtime**: added `dev.jui.signal.Binding<T>` (`get`/`set`/`update`, `of`, `ofState`, `local`, `fromReadOnly` with local override reset on parent change) and `Dom.parseIntOrKeep` / `parseLongOrKeep` / `parseDoubleOrKeep` (primitive + boxed overloads).
- **Compiler**: added `$bindable()` / `$bindable(default)` parsing (`BindableField`), `Binding<T>` fields, `Props` builder overloads (`Binding`, `Supplier` via `Binding.fromReadOnly`, boxed value), and readable/writable rewriter support. Added `bind:value`, `bind:checked`, and `bind:this` HTML directives with primitive conversion, null→`""` formatting, user-handler composition, compile-time writable-target validation, and component `bind:prop={expr}` / shorthand emission (`Binding.ofState`, bindable field, or `Binding.of`).
- **LSP**: shadow stubs + `Binding` import, `bind:*` targets projected as typed reads/assignments, `bind:` prefix stripped during sibling prop validation, bindable fields exposed as optional sibling props, and `bind:value`/`bind:checked`/`bind:this` + `$bindable` completions/hover/symbols.
- **Tests**: added runtime, compiler, LSP shadow/diagnostics/feature, and E2E coverage for all acceptance criteria (string/int/double/checkbox/select/textarea bindings, handler composition, bound + unbound `$bindable` component round-trip, `bind:this` mount/unmount reset).

## Verification

- `./scripts/verify.sh` → exit 0: Java runtime 34 passed / 0 failed; Rust workspace incl. E2E and LSP tests all passed with 0 failures (jui-compiler: 8, jui-cli e2e: 11, jui-cli lsp: 1, jui-lsp: 17).
