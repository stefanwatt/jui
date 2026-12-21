# Implement #await block, jui:boundary error boundaries, and createSubscriber

**Size:** M

## Description

Real desktop applications fetch data asynchronously, subscribe to external Java event streams (timers, file watchers, sockets, `java.util.concurrent.Flow`), and isolate UI failures so one bad component does not crash the entire GPUI window. Deliver these three capabilities cleanly using Java 25 idioms—without importing Svelte 5's experimental JS async-derived suspension machinery.

### Scope

1. **`{#await}` block (`tree-sitter-jui` + `jui-compiler` + `jui-runtime` + `jui-lsp`)**:
   - Grammar supports all standard forms:
     - Full: `{#await futureExpr} ... {:then value} ... {:catch err} ... {/await}`
     - Omit pending: `{#await futureExpr then value} ... {:catch err} ... {/await}`
     - Omit catch: `{#await futureExpr} ... {:then value} ... {/await}`
   - Runtime `Dom.mountAwait(Element parent, Node anchor, Supplier<? extends CompletionStage<T>> futureSupplier, BiConsumer<Element, Node> pendingBranch, TriConsumer<Element, Node, T> thenBranch, TriConsumer<Element, Node, Throwable> catchBranch)`:
     - Evaluates `futureSupplier.get()` inside a `RENDER` effect; increments a monotonic `token` per run so stale settlements from replaced futures are ignored.
     - **Java advantage (no flash hack needed)**: if `stage instanceof CompletableFuture<T> cf && cf.isDone()`, inspect `cf.isCompletedExceptionally()` / `cf.resultNow()` / `cf.exceptionNow()` **synchronously** and mount `{:then}` or `{:catch}` directly without ever flashing `{:pending}`!
     - Otherwise mount `{:pending}` (if provided) and attach `stage.whenComplete((val, err) -> App.dispatch(() -> { if (activeToken == token && !owner.isDisposed()) ... }))` so UI mutations always run safely on the GPUI UI thread (with a testable dispatcher hook for headless unit/E2E tests!).
     - Unwrap `CompletionException` to surface the real cause to `{:catch err}`.
   - LSP (`shadow.rs` + `features.rs`): project `{#await futureExpr}` into valid Java using a helper `T __awaitN = __unwrapFuture(futureExpr);` so `jdtls` infers the exact type of `value` inside `{:then value}` and types `err` as `Throwable` inside `{:catch err}`!
2. **Error boundaries (`<jui:boundary>`) (`tree-sitter-jui` + `jui-compiler` + `jui-runtime` + `jui-lsp`)**:
   - Syntax:
     ```html
     <jui:boundary onerror={(err, reset) -> log(err)}>
         <RiskyView />
         {#snippet failed(Throwable err, Runnable reset)}
             <p>Error: {err.getMessage()}</p>
             <button onclick={reset}>Retry</button>
         {/snippet}
     </jui:boundary>
     ```
   - Runtime (`Owner` + `ReactiveRuntime` + `Dom.mountBoundary`):
     - Attach an optional `ErrorHandler` to `Owner` (representing a boundary owner).
     - Catch both synchronous exceptions thrown during subtree mount AND exceptions thrown inside reactive effects by walking `Owner.parent` up to the nearest boundary owner.
     - On error: dispose the failed child subtree `Owner` (cleaning up partial DOM nodes and effects), invoke `onerror(err, reset)` if supplied, and mount the `failed` snippet (if an error occurs inside `failed` itself, propagate to the *parent* boundary so infinite error loops never happen).
     - Calling `reset.run()` disposes the `failed` branch and remounts the primary children.
   - LSP: map `onerror` and `failed` snippet in `shadow.rs`, do not flag `<jui:boundary>` as an unknown component in `diagnostics.rs`.
3. **External subscriptions (`Signal.createSubscriber`) & `Resource<T>` helper**:
   - `Signal.createSubscriber(Function<Runnable, Runnable> start)` returning a `Runnable subscribe`:
     - Refcounted: starts external subscription on `0 -> 1` active reactive observers; stops (runs returned cleanup) when observer count drops back to `0` (deferred until end of current reactive flush/batch so transient re-tracks don't churn the underlying resource).
     - Calling the `update` callback passed to `start` bumps an internal `State<Long>` version (safe to call via `App.dispatch`).
   - Add a small, ergonomic `Resource<T>` helper (`dev.jui.signal.Resource<T>`) wrapping reactive `loading()`, `data()`, `error()`, `reload()`, and stale-request cancellation over `CompletableFuture<T>` for imperative/reactive async data loading.

### Acceptance Criteria

- E2E tests verify:
  - Already-completed `CompletableFuture.completedFuture("ok")` renders `{:then}` on initial mount without ever mounting `{:pending}`.
  - Pending `CompletableFuture` mounts `{:pending}`, transitions to `{:then}` on completion, and ignores stale completion when the future expression switches to a newer future.
  - `<jui:boundary>` catches both a constructor/mount exception and a later reactive-effect exception, disposes leaked nodes/listeners, renders `{#snippet failed}`, and recovers cleanly when `reset` is clicked.
  - `Signal.createSubscriber` starts on first tracked read, triggers re-runs on external update, and stops automatically when the owning `{#if}` unmounts.
- `jui-lsp` infers `value` type inside `{:then value}` (e.g., `CompletableFuture<Task>` gives dot-completions on `value.`).

## Notes

- Depends on #2 (UI thread confinement & effect phases), #8 (`{#snippet}` for `failed`), and #9 (per-component `Owner`).
- Deliberately defers Svelte 5's experimental `derivedAsync` / `Batch` suspension forks.

## Notes

Implemented all three scope items:

- **`{#await}`**: added `await_block` grammar (`{#await future}`, shorthand `then`/`catch`, `{:then}`/`{:catch}` clauses) with scanner keyword disambiguation, compiler lowering/codegen (`Dom.mountAwait`), runtime `Dom.mountAwait` built on `BranchManager` with synchronous already-completed `CompletableFuture` resolution, monotonic token stale-settlement guard, `CompletionException` unwrapping, and `App.dispatch` UI-thread routing plus a testable `App.setDispatcher` hook and headless driver dispatch draining.
- **`<jui:boundary>`**: added compiler lowering/codegen (`Dom.mountBoundary`), runtime `ErrorHandler`/`Owner` boundary error routing for sync mount and reactive-effect failures, subtree DOM/effect/listener disposal, `failed` snippet mount with fallback-error propagation to parent boundaries, and `reset` recovery. Added LSP shadow projection for `onerror`/`failed`, diagnostics exemption, and tag/attribute completions.
- **Subscriptions & Resource**: added ref-counted `Signal.createSubscriber(Function<Runnable, Runnable>)` with deferred end-of-flush teardown, `dev.jui.signal.Resource<T>` with reactive `loading()`/`data()`/`error()`/`reload()` and stale-request cancellation/unwrapping, plus compiler and LSP shadow imports.
- **LSP inference**: await shadow projection uses `__jui_unwrapFuture` so `{:then value}` infers exact future type (verified via jdtls `value.` dot completion) and `{:catch err}` types as `Throwable`.

Tests verified: `(cd tree-sitter-jui && tree-sitter test && cargo test)` passes (19/19 grammar corpus tests, 4/4 Rust binding tests); `./scripts/verify.sh` passes with 0 failures (42/42 Java RuntimeTest, 21 compiler tests, 34 LSP tests, 16 E2E tests, 2 LSP integration tests, all crate tests).
