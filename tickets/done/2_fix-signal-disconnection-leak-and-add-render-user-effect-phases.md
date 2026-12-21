# Fix signal disconnection leak and add render/user effect phases

**Size:** M

## Description

`dev.jui.signal` already implements glitch-free push-pull reactivity (`DIRTY`/`CHECK`/`CLEAN`, cycle detection, `Owner` disposal, loop guard), so a ground-up Svelte-5-style array/bitmask rewrite is premature. However, four concrete correctness and ergonomics bugs in the existing engine must be fixed before building larger apps and async/lifecycle features.

### Scope

1. **Lazy upstream disconnection in `Derived.java` (fixes memory leak)**:
   - In `Derived.removeSubscriber(ReactiveObserver)`, when `subscribers.isEmpty()`, call `clearDependencies()` and reset `status = Status.DIRTY` so a `Derived` created inside a disposed `{#if}`/`{#each}` subtree never remains pinned in an ancestor `State`'s subscriber set.
   - Re-reading a disconnected `Derived` via `get()` must recompute cleanly and re-subscribe only if read inside an active observer.
   - Cache exceptions thrown during `Derived.recompute()` (or ensure consistent rethrow/cleanup without leaving `computing = true` or stale `CLEAN` status).
2. **Two-phase effect scheduler (`RENDER` vs. `USER`) in `ReactiveRuntime.java` & `Effect.java`**:
   - Right now in `crates/jui-compiler/src/codegen.rs`, `<script>` `$effect(...)` statements register *before* template markup effects, giving user effects lower creation IDs so they run *before* DOM updates.
   - Add an `EffectPhase` (`RENDER`, `USER`) to `Effect` and flush all pending `RENDER` effects (in creation-ID order) before running any `USER` effects; if a `USER` effect writes state that dirties a `RENDER` effect, flush `RENDER` effects again before continuing `USER` effects.
   - Add `Signal.renderEffect(Runnable)` (and `Signal.effectPre(Runnable)` as alias/public API) for template DOM bindings, `Dom.mountIf`, and `Dom.mountEach`. Update `codegen.rs` to emit `Signal.renderEffect(...)` for template interpolations and dynamic attributes/classes.
   - Keep `Signal.effect(...)` on `Phase.USER` (runs *after* DOM updates are queued, before `Dom.flush()` or explicitly documented relative to `Dom.flush()`—commit DOM commands before running `USER` effects if `USER` effects read DOM state, and flush again if `USER` effects mutated DOM).
3. **Ergonomic `$effect` cleanup & signal API additions (`Signal.java`)**:
   - Add `Signal.onCleanup(Runnable fn)` delegating to `ReactiveRuntime.currentOwner().onCleanup(fn)` (throws descriptive error if called outside an owner).
   - Add `Signal.effect(Supplier<Runnable> fn)` overload (runs returned `Runnable` before next re-run and on dispose via the effect's `runOwner`). Document and test Java lambda disambiguation with `Signal.effect(Runnable)` (`() -> { ... }` vs `() -> { ...; return () -> cleanup(); }`).
   - Add `Signal.effectRoot(Consumer<Runnable> fn)` (or returning `Runnable` dispose handle), `Signal.flushSync()` / `Signal.flushSync(Runnable)`, `Signal.tracking()` (`boolean`), and `Signal.state(T initial, BiPredicate<T, T> equals)` for custom equality (do **not** add `$state.raw` with `==` semantics, which breaks boxed Java primitives).
   - Update `crates/jui-compiler/src/script.rs` and `crates/jui-lsp/src/shadow.rs` for `$effect.pre(...)` and `$effect.root(...)` in lockstep.
4. **UI-thread confinement & untracked event dispatch**:
   - Add `ReactiveRuntime.bindUiThread()` / `checkUiThread()` (bound in `App.run` on the GPUI UI thread; overridable/cleared in `resetForTesting()`). Throw `IllegalStateException` immediately if `State.set`, `Effect`, or `Dom` mutation APIs are invoked from a background thread instead of via `App.dispatch(...)`.
   - Wrap event handler execution in `EventRegistry.dispatch` with `Signal.untracked(...)` inside `Signal.batch(...)`.

### Acceptance Criteria

- Disposing an `{#if}` or `{#each}` branch that reads a `Derived` backed by parent `State` leaves `0` subscribers on the parent `State`.
- A `<script>` `$effect` declared above markup observes updated DOM mutations from `RENDER` effects when state changes.
- `$effect` cleanup callbacks execute before re-runs and on owner disposal.
- Calling `state.set(...)` from a non-UI thread when bound throws `IllegalStateException` with a message pointing to `App.dispatch(...)`.
- `$effect.pre(...)` and `$effect.root(...)` compile cleanly and show zero errors in `jui-lsp` shadow Java projection.
- All unit tests in `RuntimeTest` and E2E tests (#1) pass.

## Notes

- Depends on #1 (recommended for E2E verification, though Java runtime tests can run immediately).
- Intentionally defers `deps[]`/`dv[]`/`rv` stack-slot micro-optimizations and `ASSIGNED` writable deriveds until Stage 4 profiling warrants them.
- Implemented all 4 scope items:
  1. `Derived` now lazily disconnects from upstream sources when its subscriber set becomes empty (cascading cleanly through nested deriveds), keeps old subscriptions alive during recompute to avoid transient disconnects, and caches thrown exceptions while dependencies are unchanged with clean recovery and `computing` reset.
  2. Added `EffectPhase.RENDER`/`USER` with two ordered queues in `ReactiveRuntime`; render effects always drain before user effects, DOM commands commit before user effects and again afterwards, and user writes that dirty render effects trigger another render pass before continuing user effects. Added `Signal.renderEffect(...)`/`Signal.effectPre(...)`; `Dom.mountIf`/`Dom.mountEach` and compiler-generated template interpolations, dynamic classes, and dynamic attributes now use render effects.
  3. Added `Signal.onCleanup(Runnable)`, `Signal.effect(Supplier<Runnable>)` (lambda-disambiguated from `effect(Runnable)`), `Signal.effectRoot(...)`, `Signal.flushSync()`/`flushSync(Runnable)`, `Signal.tracking()`, and `Signal.state(T, BiPredicate<T,T>)`. Extended compiler + LSP shadow support for `$effect.pre(...)` and `$effect.root(...)` in lockstep.
  4. Added `ReactiveRuntime.bindUiThread()`/`checkUiThread()` wired into `App.run` and cleared in `resetForTesting()`, with `IllegalStateException` pointing to `App.dispatch(...)` across `State`, `Effect`, `Dom`, and `EventRegistry` mutations; `EventRegistry.dispatch` now runs handlers inside `Signal.batch(() -> Signal.untracked(...))`.
- Tests added in `RuntimeTest` (20 passed, 0 failed), `crates/jui-compiler/tests/compiler_tests.rs`, and `crates/jui-lsp/src/shadow.rs`; full workspace `cargo test` passes (0 failures).
