# Add component owner isolation, Context API, lifecycle hooks, and reactive collections

**Size:** M

## Description

Multi-component desktop apps need three runtime capabilities that v0.1 lacks:
1. Per-component `Owner` isolation + hierarchical `Context` (to share theme, router, auth, or app stores without prop-drilling).
2. `onMount` / `onDestroy` lifecycle hooks and a clean root `MountHandle.unmount()`.
3. Ergonomic mutable Java collections (`ReactiveList`, `ReactiveMap`, `ReactiveSet`) so developers don't have to copy `new ArrayList<>(items)` on every mutation.

### Scope

1. **Per-component `Owner` isolation (`crates/jui-compiler/src/codegen.rs` & `dev.jui.dom.Dom`)**:
   - Currently `Component.mount(parent, anchor)` runs directly inside the caller's `Owner`, so sibling components share one `Owner`. If Component A calls `Context.set(THEME, dark)`, sibling Component B would accidentally see it!
   - Wrap every generated component's `mount()` body in a dedicated child `Owner` (`Owner __owner = Signal.createChildOwner(); __owner.runWith(() -> { ... });`), ensuring clean isolation of `Context`, `onMount`, `onDestroy`, and component-owned effects.
2. **Context API (`dev.jui.context.Context`, `ContextKey<T>`, `Owner.java`)**:
   - Store a lazily allocated `Map<ContextKey<?>, Object> context` on `Owner` (`null` until `setContext` is called—zero overhead for components that don't set context).
   - Public API:
     - `ContextKey<T> key = Context.create();` (or `Context.create("theme")` for descriptive error messages)
     - `Context.set(key, value)` (attaches to current `Owner`; throws if no active owner)
     - `Context.get(key)` (walks `Owner.parent` chain; throws descriptive `IllegalStateException` if missing)
     - `Context.find(key)` (`Optional<T>`)
     - `Context.has(key)` (`boolean`)
3. **Lifecycle & Mounting (`dev.jui.component.Lifecycle`, `MountHandle`)**:
   - `Lifecycle.onMount(Runnable fn)` and `Lifecycle.onMount(Supplier<Runnable> fn)`: registers a `Phase.USER` effect that runs once untracked after the component's initial DOM mount commits, and registers any returned cleanup `Runnable` with the component's `Owner`.
   - `Lifecycle.onDestroy(Runnable fn)`: registers directly via `Signal.onCleanup(fn)` on the component's `Owner`.
   - Top-level `onMount(...)`, `onDestroy(...)`, and `Context.set(...)` calls in `<script>`: teach `crates/jui-compiler/src/script.rs`, `codegen.rs`, and `crates/jui-lsp/src/shadow.rs` to recognize top-level lifecycle/context statements (same mechanism as top-level `$effect(...)`) and emit them inside `mount()` inside `__owner` (in source order before child markup mounts so children can call `Context.get(...)`!).
   - Return `MountHandle` (`void unmount()`) from `Dom.mountTracked` / programmatic mounting APIs.
4. **Fine-grained Reactive Collections (`dev.jui.signal`)**:
   - **`ReactiveList<T>`** (extends `AbstractList<T>` / implements `List<T>`):
     - Backed by an internal `ArrayList<T>`, a coarse `State<Long> version` signal, and a `State<Integer> size` signal (intentionally **no** per-index `State<T>` signals, avoiding $O(n)$ signal invalidation on `add(0, x)` / `remove(0)`).
     - Reads (`get`, `iterator`, `contains`, `indexOf`, `toArray`, `equals`, `hashCode`) track `version`; `size()` / `isEmpty()` track `size`; mutations (`add`, `set`, `remove`, `clear`, `addAll`, `removeIf`, `sort`, `replaceAll`) bump `version` (and `size` when length changes) inside `Signal.batch(...)`.
   - **`ReactiveMap<K, V>`** (extends `AbstractMap<K, V>` / implements `Map<K, V>`):
     - Modeled on `SvelteMap`: per-key `State<Object>` signals (created only for existing keys—never allocate a `State` on missing-key `get`/`containsKey`, which track coarse `version` instead!) + `size` signal + coarse `version` signal for iteration (`entrySet`, `keySet`, `values`).
     - Updating key `"a"` only invalidates observers reading `"a"`, not observers reading `"b"`.
   - **`ReactiveSet<T>`** (extends `AbstractSet<T>` / implements `Set<T>`):
     - Per-element presence tracking for existing entries + coarse `version` (missing checks & iteration) + `size`.

### Acceptance Criteria

- Sibling components cannot see each other's `Context.set(...)`, while arbitrarily nested descendants can read ancestor `Context.get(...)` cleanly.
- `onMount` runs *after* DOM nodes are mounted, does *not* accidentally track reactive reads inside its body, and runs its returned teardown when the enclosing `{#if}` / `{#each}` branch unmounts.
- `ReactiveList<Task>`: calling `items.add(...)` / `items.removeIf(...)` inside `App.jui` updates `{#each items as task}` and `$derived(items.isEmpty())` reactively without copying the list.
- `ReactiveMap<String, Integer>`: calling `map.put("a", 2)` triggers an effect reading `map.get("a")` and does **not** trigger an effect reading `map.get("b")`, and reading 10,000 missing keys allocates 0 per-key signals.
- `jui-lsp` compiles and type-checks top-level `onMount(...)` / `onDestroy(...)` / `Context.set(...)` without errors.

## Notes

- Depends on #2 (effect phases, `onCleanup`, `Derived` disconnection).
- Note carefully: `<script>` field initializers run in the component's **constructor** (before `mount()`), whereas `Context.set` / `onMount` must run inside the component's child `Owner` in `mount()`. If a user wants `Theme t = Context.get(THEME);` in `<script>`, verify whether constructor runs inside parent's `Owner` (yes—`new Child(...)` executes inside parent's `mount()`'s `__owner`, so `Context.get` works in BOTH constructor initializers and `mount()`!). Document and test this invariant explicitly.

### Implementation summary (agent)

- Every generated component `mount()` body is wrapped in `Owner __owner = Signal.createChildOwner(); __owner.runWith(() -> { ... });`, giving sibling isolation and automatic child/teardown cleanup.
- Added `dev.jui.context.Context` / `ContextKey<T>` with lazily allocated `Owner.context` map (`null` until `setContext`) and `Owner` implementing `MountHandle` (`unmount()`).
- Added `dev.jui.component.Lifecycle` (`onMount`, `onDestroy`), `MountHandle`, and deferred USER-phase effects via `Signal.deferredEffect(...)`; `Lifecycle.onMount` runs once untracked after DOM commit and attaches returned cleanups to the component owner. `Dom.mountTracked` flushes deferred mount effects after initial mount.
- Compiler `script.rs` / `codegen.rs` and LSP `shadow.rs` / `features.rs` recognize top-level `onMount(...)`, `onDestroy(...)`, `Context.set(...)` (plus `Lifecycle.*` qualified forms), emitting them inside `mount()` in source order before markup, with ergonomic runtime/static imports.
- Added `ReactiveList`, `ReactiveMap` (per-key signals only for existing keys; missing reads allocate zero signals), and `ReactiveSet` with batching/size/version signals.
- Constructor-vs-mount invariant verified in E2E: nested `Consumer` reads ancestor context in both constructor field initializer and `onMount`; sibling reads parent context, not provider sibling context.
- Tests added in `RuntimeTest.java`, `compiler_tests.rs`, `jui-lsp` shadow/diagnostics tests, and `e2e_tests.rs`.
- Full verification: `./scripts/verify.sh` passed (RuntimeTest 27/27; all Rust/compiler/LSP/E2E tests 0 failures).
