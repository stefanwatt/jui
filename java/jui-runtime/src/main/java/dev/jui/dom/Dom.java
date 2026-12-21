package dev.jui.dom;

import dev.jui.App;
import dev.jui.component.Slot;
import dev.jui.component.Snippet2;
import dev.jui.ffi.CommandBuffer;
import dev.jui.ffi.CommandSink;
import dev.jui.ffi.NativeHost;
import dev.jui.signal.ErrorHandler;
import dev.jui.signal.Owner;
import dev.jui.signal.Signal;
import dev.jui.signal.State;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.concurrent.CompletionStage;
import java.util.function.BiConsumer;
import java.util.function.Function;
import java.util.function.Supplier;

/**
 * Retained DOM factory, command-buffer coordinator, and reactive control-flow mounter ({@code #if}, {@code #each}).
 */
public final class Dom {
    /**
     * Item mounting callback for {@link #mountEach(Element, Node, Supplier, Function, EachItemMounter)}.
     */
    @FunctionalInterface
    public interface EachItemMounter<T> {
        void mount(Element parent, Node anchor, Supplier<T> item, Supplier<Integer> index);
    }

    /**
     * Mounts a resolved snippet object (e.g. {@code Snippet0}..{@code Snippet4} or {@code Slot})
     * inside a reactive render region with full compile-time type safety.
     */
    @FunctionalInterface
    public interface SnippetBinder<S> {
        void mount(S snippet, Element parent, Node anchor);
    }

    private static final CommandBuffer commandBuffer = new CommandBuffer();
    private static final Deque<MountRegion> mountRegionStack = new ArrayDeque<>();
    private static final MountRegion NON_TRACKING_REGION = new MountRegion(null);

    private static CommandSink commandSink = NativeHost::flushCommands;
    private static int nextNodeId = 1;
    private static Element rootElement = new Element(0);

    static {
        Signal.setPostFlushHook(Dom::flush);
    }

    private Dom() {}

    /**
     * Returns the virtual document root element ({@code id == 0}).
     */
    public static Element root() {
        return rootElement;
    }

    /**
     * Creates a new element node with a monotonically increasing {@code u32} ID starting at 1.
     */
    public static Element createElement(String tag) {
        Signal.checkUiThread();
        Objects.requireNonNull(tag, "tag");
        int id = nextNodeId++;
        commandBuffer.createElement(id, tag);
        return new Element(id, tag);
    }

    /**
     * Creates a new text node with the given initial text.
     */
    public static TextNode createText(String text) {
        Signal.checkUiThread();
        int id = nextNodeId++;
        commandBuffer.createText(id, text);
        return new TextNode(id);
    }

    /**
     * Creates a non-text structural anchor node used for {@code #if} and {@code #each}.
     */
    public static AnchorNode createAnchor() {
        Signal.checkUiThread();
        int id = nextNodeId++;
        commandBuffer.createAnchor(id);
        return new AnchorNode(id);
    }

    /**
     * Parses an integer from user input, returning {@code keep} for transient invalid edits
     * (such as {@code ""} or {@code "-"} while typing) instead of throwing.
     */
    public static int parseIntOrKeep(String value, int keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Integer.parseInt(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Boxed overload of {@link #parseIntOrKeep(String, int)} that preserves {@code null} fallbacks.
     */
    public static Integer parseIntOrKeep(String value, Integer keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Integer.valueOf(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Parses a long from user input, returning {@code keep} for transient invalid edits.
     */
    public static long parseLongOrKeep(String value, long keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Long.parseLong(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Boxed overload of {@link #parseLongOrKeep(String, long)} that preserves {@code null} fallbacks.
     */
    public static Long parseLongOrKeep(String value, Long keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Long.valueOf(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Parses a double from user input, returning {@code keep} for transient invalid edits.
     */
    public static double parseDoubleOrKeep(String value, double keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Double.parseDouble(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Boxed overload of {@link #parseDoubleOrKeep(String, double)} that preserves {@code null} fallbacks.
     */
    public static Double parseDoubleOrKeep(String value, Double keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Double.valueOf(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Registers a scoped CSS rule with the native style engine.
     */
    public static void registerCssRule(String selector, String declarations) {
        Signal.checkUiThread();
        commandBuffer.registerCssRule(selector, declarations);
    }

    /**
     * Clears all registered CSS rules on the native host (used by hot reload).
     */
    public static void clearCssRules() {
        Signal.checkUiThread();
        commandBuffer.clearCssRules();
    }

    /**
     * Flushes all buffered DOM commands to the configured {@link CommandSink} (no-op if empty).
     */
    public static void flush() {
        Signal.checkUiThread();
        commandBuffer.flushTo(commandSink);
    }

    /**
     * Configures the command sink (defaults to {@link NativeHost#flushCommands(byte[], int)}).
     */
    public static void setCommandSink(CommandSink sink) {
        commandSink = Objects.requireNonNull(sink, "sink");
    }

    /**
     * Resets DOM, event registry, node IDs, command buffer, and reactive scheduler for deterministic unit tests.
     */
    public static void resetForTesting(CommandSink sink) {
        commandSink = Objects.requireNonNull(sink, "sink");
        nextNodeId = 1;
        rootElement = new Element(0);
        commandBuffer.clear();
        mountRegionStack.clear();
        EventRegistry.reset();
        Signal.resetForTesting();
        Signal.setPostFlushHook(Dom::flush);
    }

    /**
     * Mounts markup inside a new root {@link Owner} whose disposal automatically removes every
     * top-level DOM node inserted into {@code parent}, disposes all nested effects/owners, and
     * unregisters all subtree event listeners. Used for root mounting and in-window hot reload.
     *
     * <p>This is the only place {@link MountRegion} is still used: nested control-flow branches and
     * keyed list items manage their own DOM ranges through {@link BranchManager} and per-entry
     * ranges.
     */
    public static Owner mountTracked(Element parent, Node anchor, BiConsumer<Element, Node> mounter) {
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(mounter, "mounter");
        Owner owner = Signal.createRoot(root -> {
            MountRegion region = new MountRegion(parent);
            root.onCleanup(region::removeAll);
            mountRegionStack.push(region);
            try {
                mounter.accept(parent, anchor);
            } finally {
                mountRegionStack.pop();
            }
        });
        // Run deferred lifecycle hooks (onMount) now that the initial DOM mount has been built;
        // the scheduler commits buffered DOM commands before user effects run.
        Signal.flushPendingEffects();
        return owner;
    }

    /**
     * Reactive conditional block ({@code {#if} ... {:else} ... {/if}}).
     * Cleanly mounts/disposes branch {@link Owner}s and removes all top-level DOM nodes of the replaced branch.
     */
    public static void mountIf(
            Element parent,
            Node anchor,
            Supplier<Boolean> condition,
            BiConsumer<Element, Node> thenBranch,
            BiConsumer<Element, Node> elseBranch
    ) {
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(condition, "condition");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();
        BranchManager<Boolean> branches = new BranchManager<>(parent, anchor, hostOwner);

        hostOwner.runWith(() -> Signal.renderEffect(() -> {
            boolean next = Boolean.TRUE.equals(condition.get());
            if (branches.isActive(next)) {
                return;
            }
            Signal.untracked(() -> {
                branches.mount(next, next ? thenBranch : elseBranch);
                return null;
            });
        }));
    }

    /**
     * Reactive snippet render tag ({@code {@render snippet(...)}}).
     *
     * <p>Tracks the snippet reference reactively and disposes/remounts the snippet's DOM subtree
     * and {@link Owner} whenever the snippet identity changes or toggles between {@code null} and
     * non-null. Argument updates are handled by the reactive argument suppliers passed by the
     * snippet binder, so argument changes update the rendered DOM in place without remounting.
     * A {@code null} snippet renders nothing (equivalent to {@code ?.(...)}).
     */
    public static void mountRender(Element parent, Node anchor, Supplier<Slot> resolved) {
        mountRender(parent, anchor, resolved, true);
    }

    /**
     * Reactive snippet render tag with explicit null handling.
     * When {@code optional} is {@code false}, a {@code null} snippet throws a clear
     * {@link NullPointerException}; when {@code true}, it renders nothing.
     */
    public static void mountRender(Element parent, Node anchor, Supplier<Slot> resolved, boolean optional) {
        mountRender(
                parent,
                anchor,
                resolved,
                optional,
                (snippet, p, a) -> ((Slot) snippet).mount(p, a));
    }

    /**
     * Reactive typed snippet render tag ({@code {@render snippet(args...)}} and
     * {@code {@render snippet?.(args...)}}).
     */
    public static <S> void mountRender(
            Element parent,
            Node anchor,
            Supplier<S> resolved,
            boolean optional,
            SnippetBinder<S> binder
    ) {
        Signal.checkUiThread();
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(resolved, "resolved");
        Objects.requireNonNull(binder, "binder");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();
        BranchManager<Object> branches = new BranchManager<>(parent, anchor, hostOwner);

        final Object[] currentSnippetRef = new Object[1];
        final boolean[] initializedRef = new boolean[1];

        hostOwner.runWith(() -> Signal.renderEffect(() -> {
            S next = resolved.get();
            if (initializedRef[0] && currentSnippetRef[0] == next) {
                return;
            }
            Signal.untracked(() -> {
                initializedRef[0] = true;
                currentSnippetRef[0] = next;
                if (next == null) {
                    branches.mount(null, null);
                    if (!optional) {
                        throw new NullPointerException(
                                "Cannot render a null snippet (`{@render ...}`); use `?.(...)` for an optional snippet");
                    }
                    return null;
                }
                final S snippet = next;
                branches.mount(snippet, (p, a) -> binder.mount(snippet, p, a));
                return null;
            });
        }));
    }

    /**
     * Reactive keyed block ({@code {#key expr} ... {/key}}).
     * Disposes the previous branch {@link Owner} and DOM nodes and remounts {@code body} whenever the
     * key changes ({@code !Objects.equals(prevKey, nextKey)}). Always mounts on the initial run.
     */
    public static void mountKey(
            Element parent,
            Node anchor,
            Supplier<Object> keySupplier,
            BiConsumer<Element, Node> body
    ) {
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(keySupplier, "keySupplier");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();
        BranchManager<Object> branches = new BranchManager<>(parent, anchor, hostOwner);

        hostOwner.runWith(() -> Signal.renderEffect(() -> {
            Object nextKey = keySupplier.get();
            if (branches.isActive(nextKey)) {
                return;
            }
            Signal.untracked(() -> {
                branches.mount(nextKey, body);
                return null;
            });
        }));
    }

    private static final String AWAIT_PENDING = "pending";
    private static final String AWAIT_THEN = "then";
    private static final String AWAIT_CATCH = "catch";

    private record AwaitBranchKey(long token, String kind) {}

    /**
     * Reactive {@code {#await futureExpr} ... {:then value} ... {:catch err} ... {/await}} block.
     *
     * <p>Evaluates {@code futureSupplier} inside a render effect and uses a monotonic token so
     * stale settlements from replaced futures are ignored. Already-completed
     * {@link CompletableFuture} instances are resolved synchronously so {@code {:then}} or
     * {@code {:catch}} mounts immediately without ever mounting {@code {:pending}}.
     */
    public static <T> void mountAwait(
            Element parent,
            Node anchor,
            Supplier<? extends CompletionStage<T>> futureSupplier,
            BiConsumer<Element, Node> pendingBranch,
            TriConsumer<Element, Node, T> thenBranch,
            TriConsumer<Element, Node, Throwable> catchBranch
    ) {
        Signal.checkUiThread();
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(futureSupplier, "futureSupplier");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();
        BranchManager<AwaitBranchKey> branches = new BranchManager<>(parent, anchor, hostOwner);
        final long[] tokenRef = new long[1];

        hostOwner.runWith(() -> Signal.renderEffect(() -> {
            long token = ++tokenRef[0];
            CompletionStage<T> stage = futureSupplier.get();

            if (stage == null) {
                Signal.untracked(() -> {
                    branches.mount(new AwaitBranchKey(token, AWAIT_PENDING), pendingBranch);
                    return null;
                });
                return;
            }

            if (stage instanceof CompletableFuture<?> cf && cf.isDone()) {
                T value = null;
                Throwable error = null;
                if (cf.isCompletedExceptionally()) {
                    try {
                        cf.join();
                    } catch (Throwable t) {
                        error = unwrapCompletion(t);
                    }
                    if (error == null) {
                        error = unwrapCompletion(cf.exceptionNow());
                    }
                } else {
                    @SuppressWarnings("unchecked")
                    T resolved = (T) cf.resultNow();
                    value = resolved;
                }
                final T settledValue = value;
                final Throwable settledError = error;
                Signal.untracked(() -> {
                    mountAwaitSettled(hostOwner, branches, token, settledValue, settledError, thenBranch, catchBranch);
                    return null;
                });
                return;
            }

            Signal.untracked(() -> {
                branches.mount(new AwaitBranchKey(token, AWAIT_PENDING), pendingBranch);
                return null;
            });

            stage.whenComplete((value, failure) -> {
                App.dispatch(() -> {
                    if (tokenRef[0] != token || hostOwner.isDisposed()) {
                        return;
                    }
                    Signal.untracked(() -> {
                        try {
                            if (failure != null) {
                                mountAwaitSettled(
                                        hostOwner, branches, token, null, unwrapCompletion(failure), thenBranch, catchBranch);
                            } else {
                                mountAwaitSettled(hostOwner, branches, token, value, null, thenBranch, catchBranch);
                            }
                        } catch (Throwable t) {
                            if (!hostOwner.reportError(t)) {
                                rethrowUnchecked(t);
                            }
                        }
                        return null;
                    });
                });
            });
        }));
    }

    private static <T> void mountAwaitSettled(
            Owner hostOwner,
            BranchManager<AwaitBranchKey> branches,
            long token,
            T value,
            Throwable error,
            TriConsumer<Element, Node, T> thenBranch,
            TriConsumer<Element, Node, Throwable> catchBranch
    ) {
        if (error != null) {
            if (catchBranch == null) {
                branches.mount(new AwaitBranchKey(token, AWAIT_CATCH), null);
                if (!hostOwner.reportError(error)) {
                    rethrowUnchecked(error);
                }
                return;
            }
            branches.mount(
                    new AwaitBranchKey(token, AWAIT_CATCH),
                    (p, a) -> catchBranch.accept(p, a, error));
        } else {
            branches.mount(
                    new AwaitBranchKey(token, AWAIT_THEN),
                    thenBranch == null ? null : (p, a) -> thenBranch.accept(p, a, value));
        }
    }

    private static void rethrowUnchecked(Throwable error) {
        if (error instanceof RuntimeException runtime) {
            throw runtime;
        }
        if (error instanceof Error err) {
            throw err;
        }
        throw new RuntimeException(error);
    }

    private static Throwable unwrapCompletion(Throwable err) {
        Throwable current = err;
        while ((current instanceof CompletionException || current instanceof java.util.concurrent.ExecutionException)
                && current.getCause() != null) {
            current = current.getCause();
        }
        return current;
    }

    /**
     * Error boundary mount ({@code <jui:boundary onerror={...}> ... {#snippet failed(...)} ... {/snippet} ...}).
     *
     * <p>Attaches an {@link ErrorHandler} to the boundary {@link Owner}. Synchronous mount failures
     * and reactive-effect failures walk the owner chain to the nearest boundary, dispose the failed
     * subtree DOM/effects/listeners, invoke {@code onError}, and mount the {@code failed} snippet.
     * Errors inside the fallback propagate to the parent boundary to prevent infinite loops.
     */
    public static void mountBoundary(
            Element parent,
            Node anchor,
            BiConsumer<Element, Node> children,
            ErrorHandler onError,
            Snippet2<Throwable, Runnable> failed
    ) {
        Signal.checkUiThread();
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(children, "children");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();
        new BoundaryRunner(parent, anchor, hostOwner, children, onError, failed);
    }

    private static final class BoundaryRunner {
        private final Owner hostOwner;
        private final BranchManager<String> branches;
        private final BiConsumer<Element, Node> children;
        private final ErrorHandler onError;
        private final Snippet2<Throwable, Runnable> failed;
        private final Runnable reset = this::doReset;
        private boolean showingFailed;
        private boolean inOnError;

        BoundaryRunner(
                Element parent,
                Node anchor,
                Owner hostOwner,
                BiConsumer<Element, Node> children,
                ErrorHandler onError,
                Snippet2<Throwable, Runnable> failed
        ) {
            this.hostOwner = hostOwner;
            this.children = children;
            this.onError = onError;
            this.failed = failed;
            this.branches = new BranchManager<>(parent, anchor, hostOwner);
            hostOwner.onCleanup(() -> hostOwner.setErrorHandler(null));
            installHandler();
            mountPrimary();
        }

        private void installHandler() {
            hostOwner.setErrorHandler((error, ignoredReset) -> handleError(error));
        }

        private void mountPrimary() {
            if (hostOwner.isDisposed()) {
                return;
            }
            showingFailed = false;
            installHandler();
            try {
                branches.mount("primary", (p, a) -> children.accept(p, a));
            } catch (Throwable t) {
                handleError(t);
            }
        }

        private void handleError(Throwable error) {
            if (showingFailed) {
                if (!hostOwner.reportErrorToParent(error)) {
                    rethrowBoundary(error);
                }
                return;
            }

            branches.clearActive();
            showingFailed = true;
            // Clear our handler while the fallback branch is active so errors inside `failed`
            // propagate to the parent boundary instead of looping back here.
            hostOwner.setErrorHandler(null);

            if (onError != null) {
                inOnError = true;
                try {
                    onError.handle(error, reset);
                } catch (Throwable handlerError) {
                    if (hostOwner.reportErrorToParent(handlerError)) {
                        return;
                    }
                    rethrowBoundary(handlerError);
                } finally {
                    inOnError = false;
                }
            }

            if (!showingFailed || hostOwner.isDisposed()) {
                return;
            }

            try {
                branches.mount("failed", (p, a) -> {
                    if (failed != null) {
                        failed.mount(p, a, () -> error, () -> reset);
                    }
                });
            } catch (Throwable fallbackError) {
                branches.clearActive();
                if (!hostOwner.reportErrorToParent(fallbackError)) {
                    rethrowBoundary(fallbackError);
                }
            }
        }

        private void doReset() {
            Signal.checkUiThread();
            if (!showingFailed) {
                return;
            }
            if (inOnError) {
                App.dispatch(this::doReset);
                return;
            }
            branches.clearActive();
            showingFailed = false;
            if (hostOwner.isDisposed()) {
                return;
            }
            mountPrimary();
        }

        private static void rethrowBoundary(Throwable error) {
            if (error instanceof RuntimeException runtime) {
                throw runtime;
            }
            if (error instanceof Error err) {
                throw err;
            }
            throw new RuntimeException(error);
        }
    }

    /**
     * Reactive keyed list reconciliation ({@code {#each items as item, i (key)} ... {/each}}).
     * Reuses existing keyed item {@link Owner}s and DOM nodes in place, updates their reactive {@code item}
     * and {@code index} suppliers, reorders via {@code INSERT_BEFORE}, mounts new keys, and disposes removed keys.
     */
    public static <T> void mountEach(
            Element parent,
            Node anchor,
            Supplier<Iterable<T>> items,
            Function<T, Object> keyFn,
            EachItemMounter<T> factory
    ) {
        mountEach(parent, anchor, items, keyFn, factory, null);
    }

    /**
     * Reactive keyed list reconciliation with an optional empty-list {@code {:else}} branch.
     *
     * <p>When the list is empty, all item entries are disposed and {@code elseBranch} is mounted
     * inside its own {@link Owner} branch. When the list becomes non-empty, the {@code else} branch
     * is disposed before mounting/reconciling items. When the {@code {#each}} is the sole child
     * region of {@code parent}, clearing a non-empty list emits a single {@code CLEAR_CHILDREN}
     * command and restores the trailing anchor.
     *
     * <p>Duplicate keys returned by an explicit {@code keyFn} are never silently hidden: a clear
     * warning is logged to {@code System.err} by default. Set the system property
     * {@code jui.duplicateKeyMode=error} (or {@code -Djui.strictKeys=true}) to fail loudly with an
     * {@link IllegalStateException} instead, or {@code jui.duplicateKeyMode=off} to silence warnings.
     */
    public static <T> void mountEach(
            Element parent,
            Node anchor,
            Supplier<Iterable<T>> items,
            Function<T, Object> keyFn,
            EachItemMounter<T> factory,
            BiConsumer<Element, Node> elseBranch
    ) {
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(items, "items");
        Objects.requireNonNull(factory, "factory");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();

        final EachList<T> entryList = new EachList<>();
        final List<EachEntry<T>> currentEntries = new ArrayList<>();
        final Map<Object, EachEntry<T>> entriesByKey = new LinkedHashMap<>();

        final AnchorNode rangeStart = AnchorNode.rangeBoundary();
        final AnchorNode rangeEnd = AnchorNode.rangeBoundary();
        insertInternalBefore(parent, rangeStart, anchor);
        insertInternalBefore(parent, rangeEnd, anchor);
        hostOwner.onCleanup(() -> removeRange(parent, rangeStart, rangeEnd));

        final BranchManager<Boolean> elseManager = new BranchManager<>(parent, anchor, hostOwner);

        hostOwner.runWith(() -> Signal.renderEffect(() -> {
            Iterable<T> iterable = items.get();
            List<T> nextItems = new ArrayList<>();
            if (iterable != null) {
                for (T item : iterable) {
                    nextItems.add(item);
                }
            }

            Signal.untracked(() -> {
                int count = nextItems.size();

                if (count == 0) {
                    if (!currentEntries.isEmpty()) {
                        if (canFastClearEach(parent, anchor, rangeStart, rangeEnd)) {
                            emitClearChildren(parent.id());
                            discardRangeContent(parent, rangeStart, rangeEnd);
                            if (anchor != null
                                    && !anchor.isInternal()
                                    && anchor.parent == parent
                                    && anchor instanceof AnchorNode) {
                                emitRecreateAnchor(parent, anchor);
                            }
                            for (EachEntry<T> entry : currentEntries) {
                                entry.owner.dispose();
                            }
                        } else {
                            for (EachEntry<T> entry : currentEntries) {
                                entry.owner.dispose();
                            }
                        }
                        currentEntries.clear();
                        entriesByKey.clear();
                        entryList.clear();
                    }

                    if (elseBranch != null && !elseManager.isActive(Boolean.TRUE)) {
                        elseManager.mount(Boolean.TRUE, elseBranch);
                    }
                    return null;
                }

                // Non-empty list: dispose any active {:else} branch first.
                if (elseManager.hasActiveBranch()) {
                    elseManager.clearActive();
                }

                List<Object> nextKeys = new ArrayList<>(count);
                Map<Object, Integer> keyOccurrences = new HashMap<>();
                Set<Object> nextKeySet = new HashSet<>(count * 2);

                for (int i = 0; i < count; i++) {
                    T item = nextItems.get(i);
                    Object rawKey = keyFn != null ? keyFn.apply(item) : item;
                    int occurrence = keyOccurrences.merge(rawKey, 1, Integer::sum) - 1;
                    if (occurrence > 0 && keyFn != null) {
                        reportDuplicateKey(rawKey, occurrence);
                    }
                    Object effectiveKey = occurrence == 0 ? rawKey : new DuplicateKey(rawKey, occurrence);
                    nextKeys.add(effectiveKey);
                    nextKeySet.add(effectiveKey);
                }

                // 1. Dispose and remove entries whose keys are no longer present.
                for (Map.Entry<Object, EachEntry<T>> existing : entriesByKey.entrySet()) {
                    if (!nextKeySet.contains(existing.getKey())) {
                        EachEntry<T> entry = existing.getValue();
                        entryList.unlink(entry);
                        entry.owner.dispose();
                    }
                }

                // 2. Reuse existing entries (updating item/index signals) and reserve slots for new keys.
                List<EachEntry<T>> nextEntries = new ArrayList<>(count);
                for (int i = 0; i < count; i++) {
                    nextEntries.add(null);
                }
                Map<Object, EachEntry<T>> nextEntriesByKey = new LinkedHashMap<>(count * 2);

                for (int i = 0; i < count; i++) {
                    EachEntry<T> entry = entriesByKey.get(nextKeys.get(i));
                    if (entry != null) {
                        entry.itemState.set(nextItems.get(i));
                        entry.indexState.set(i);
                        nextEntries.set(i, entry);
                        nextEntriesByKey.put(nextKeys.get(i), entry);
                    }
                }

                // 3. Mount new entries for new keys in forward order in O(n) by precomputing the
                // next existing entry after each index.
                @SuppressWarnings("unchecked")
                EachEntry<T>[] nextExistingAfter = new EachEntry[count];
                EachEntry<T> nextExisting = null;
                for (int i = count - 1; i >= 0; i--) {
                    nextExistingAfter[i] = nextExisting;
                    EachEntry<T> candidate = nextEntries.get(i);
                    if (candidate != null) {
                        nextExisting = candidate;
                    }
                }
                for (int i = 0; i < count; i++) {
                    if (nextEntries.get(i) != null) {
                        continue;
                    }
                    EachEntry<T> before = nextExistingAfter[i];
                    Node targetBoundary = before != null ? before.startAnchor : rangeEnd;
                    AnchorNode start = AnchorNode.rangeBoundary();
                    AnchorNode end = AnchorNode.rangeBoundary();
                    insertInternalBefore(parent, start, targetBoundary);
                    insertInternalBefore(parent, end, targetBoundary);

                    Owner itemOwner = hostOwner.createChild();
                    State<T> itemState = Signal.state(nextItems.get(i));
                    State<Integer> indexState = Signal.state(i);
                    EachEntry<T> entry = new EachEntry<>(itemOwner, itemState, indexState, start, end);
                    itemOwner.onCleanup(() -> removeRange(parent, start, end));
                    entryList.insertBefore(entry, before);

                    pushNonTrackingRegion();
                    try {
                        final State<T> itemSignal = itemState;
                        final State<Integer> indexSignal = indexState;
                        itemOwner.runWith(() -> factory.mount(
                                parent, end, itemSignal::get, indexSignal::get));
                    } finally {
                        popNonTrackingRegion();
                    }

                    nextEntries.set(i, entry);
                    nextEntriesByKey.put(nextKeys.get(i), entry);
                }

                // 4. Linear-time forward reconciliation: move the shorter contiguous run of entries.
                reconcileEachOrder(parent, entryList, nextEntries, rangeEnd);

                currentEntries.clear();
                currentEntries.addAll(nextEntries);
                entriesByKey.clear();
                entriesByKey.putAll(nextEntriesByKey);
                return null;
            });
        }));
    }

    private static void reportDuplicateKey(Object key, int occurrence) {
        String mode = System.getProperty("jui.duplicateKeyMode", "").trim().toLowerCase(java.util.Locale.ROOT);
        boolean strict = mode.equals("error") || mode.equals("strict") || mode.equals("throw") || mode.equals("fail")
                || (mode.isEmpty() && (Boolean.getBoolean("jui.strictKeys")
                || Boolean.getBoolean("jui.strictDuplicateKeys")
                || Boolean.getBoolean("jui.devMode")));
        String message = "[JUI] Duplicate {#each} key `" + key + "` (occurrence " + (occurrence + 1)
                + "); keys returned by an explicit key expression must be unique";
        if (strict) {
            throw new IllegalStateException(message);
        }
        if (!mode.equals("off") && !mode.equals("ignore") && !mode.equals("silent")) {
            System.err.println(message);
        }
    }

    // ---- Linear-time {#each} range reconciliation ----

    /**
     * Reorders entry ranges to match {@code desired} using a forward matched/stashed run-length
     * heuristic. Each iteration finds the matched desired run {@code M} starting at the next desired
     * entry and the stashed old prefix {@code S} preceding it in the current sibling order, then
     * moves whichever contiguous block is shorter ({@code S} after {@code M} or {@code M} before
     * {@code S}). Total work is linear because each entry is finalized as part of a matched run at
     * most once and the bounded scan of {@code S} is capped by the matched run length.
     */
    private static <T> void reconcileEachOrder(
            Element parent,
            EachList<T> list,
            List<EachEntry<T>> desired,
            AnchorNode rangeEnd
    ) {
        int count = desired.size();
        int d = 0;
        EachEntry<T> cursor = list.head;
        while (d < count) {
            EachEntry<T> target = desired.get(d);

            // Compute forward matched run length m starting at target (desired adjacency in current order).
            int matched = 1;
            EachEntry<T> tailM = target;
            while (d + matched < count && tailM.nextEntry == desired.get(d + matched)) {
                tailM = desired.get(d + matched);
                matched++;
            }

            // Scan the current prefix S before target, capped at matched entries to stay linear.
            int scanned = 0;
            EachEntry<T> scan = cursor;
            while (scanned <= matched && scan != null && scan != target) {
                scan = scan.nextEntry;
                scanned++;
            }
            boolean foundWithinMatched = scan == target && scanned <= matched;

            if (scanned == 0 && foundWithinMatched) {
                // target is already at cursor; matched run M stays put.
            } else if (foundWithinMatched && scanned < matched) {
                // Shorter block is S (stashed prefix): move S after M, before R (or range end).
                EachEntry<T> sHead = cursor;
                EachEntry<T> sTail = target.prevEntry;
                EachEntry<T> rHead = tailM.nextEntry;
                moveEntryBlock(parent, list, sHead, sTail, rHead, rangeEnd);
            } else {
                // Shorter (or equal) block is M: move M before S (cursor).
                moveEntryBlock(parent, list, target, tailM, cursor, rangeEnd);
            }

            d += matched;
            cursor = tailM.nextEntry;
        }
    }

    private static <T> void moveEntryBlock(
            Element parent,
            EachList<T> list,
            EachEntry<T> first,
            EachEntry<T> last,
            EachEntry<T> before,
            AnchorNode rangeEnd
    ) {
        if (last.nextEntry == before) {
            return;
        }
        Node targetNode = before != null ? before.startAnchor : rangeEnd;
        moveRangeBefore(parent, first.startAnchor, last.endAnchor, targetNode);
        list.moveBefore(first, last, before);
    }

    // ---- Package-private DOM mutation & range helpers ----

    static void appendChild(Element parent, Node child) {
        Signal.checkUiThread();
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(child, "child");
        linkChildBefore(parent, child, null);
        recordInsertedNode(parent, child);
        commandBuffer.appendChild(parent.id(), child.id());
    }

    static void insertBefore(Element parent, Node child, Node anchor) {
        Signal.checkUiThread();
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(child, "child");
        if (child == anchor) {
            return;
        }
        linkChildBefore(parent, child, anchor);
        recordInsertedNode(parent, child);
        commandBuffer.insertBefore(parent.id(), child.id(), resolveNativeAnchor(parent, anchor));
    }

    private static void moveBefore(Element parent, Node child, Node anchor) {
        Signal.checkUiThread();
        if (child == anchor || isImmediatelyBefore(parent, child, anchor)) {
            return;
        }
        linkChildBefore(parent, child, anchor);
        commandBuffer.insertBefore(parent.id(), child.id(), resolveNativeAnchor(parent, anchor));
    }

    /**
     * Inserts an internal range-boundary anchor into the Java sibling chain without emitting any
     * native command.
     */
    static void insertInternalBefore(Element parent, Node internal, Node anchor) {
        Signal.checkUiThread();
        linkChildBefore(parent, internal, anchor);
    }

    private static void linkChildBefore(Element parent, Node child, Node anchor) {
        if (child.parent != null) {
            child.parent.unlinkChild(child);
        }
        child.parent = parent;
        Node insertAnchor = (anchor != null && anchor.parent == parent) ? anchor : null;
        if (insertAnchor == null) {
            Node last = parent.lastChild;
            child.prevSibling = last;
            child.nextSibling = null;
            if (last != null) {
                last.nextSibling = child;
            } else {
                parent.firstChild = child;
            }
            parent.lastChild = child;
        } else {
            Node prev = insertAnchor.prevSibling;
            child.prevSibling = prev;
            child.nextSibling = insertAnchor;
            insertAnchor.prevSibling = child;
            if (prev != null) {
                prev.nextSibling = child;
            } else {
                parent.firstChild = child;
            }
        }
    }

    private static int resolveNativeAnchor(Element parent, Node anchor) {
        if (anchor == null) {
            return 0;
        }
        if (!anchor.isInternal()) {
            return anchor.id();
        }
        if (anchor.parent != parent) {
            return 0;
        }
        Node next = anchor.nextSibling;
        while (next != null && next.isInternal()) {
            next = next.nextSibling;
        }
        return next == null ? 0 : next.id();
    }

    private static void recordInsertedNode(Element parent, Node child) {
        if (child.isInternal()) {
            return;
        }
        MountRegion top = mountRegionStack.peek();
        if (top != null && top.targetParent == parent) {
            top.recordNode(child);
        }
    }

    static void pushNonTrackingRegion() {
        mountRegionStack.push(NON_TRACKING_REGION);
    }

    static void popNonTrackingRegion() {
        mountRegionStack.pop();
    }

    /**
     * Removes all nodes strictly between {@code start} and {@code end}, leaving the two range
     * boundaries linked in place. Real nodes emit {@code REMOVE_NODE}; internal nested range
     * boundaries are discarded silently.
     */
    static void clearRangeContent(Element parent, Node start, Node end) {
        if (start == null || end == null) {
            return;
        }
        if (start.parent != parent || end.parent != parent) {
            return;
        }
        Node node = start.nextSibling;
        while (node != null && node != end) {
            Node next = node.nextSibling;
            if (node.parent == parent) {
                if (node.isInternal()) {
                    parent.unlinkChild(node);
                    node.markRemovedAndCleanupSubtree();
                } else {
                    node.remove();
                }
            }
            node = next;
        }
    }

    /**
     * Removes all nodes strictly between {@code start} and {@code end} without emitting per-node
     * removal commands (used after a native {@code CLEAR_CHILDREN}), marking every subtree clean.
     */
    static void discardRangeContent(Element parent, Node start, Node end) {
        if (start == null || end == null) {
            return;
        }
        if (start.parent != parent || end.parent != parent) {
            return;
        }
        Node node = start.nextSibling;
        while (node != null && node != end) {
            Node next = node.nextSibling;
            if (node.parent == parent) {
                parent.unlinkChild(node);
            }
            node.markRemovedAndCleanupSubtree();
            node = next;
        }
    }

    /**
     * Removes all nodes in the inclusive range {@code [start, end]} together with the two internal
     * boundary anchors.
     */
    static void removeRange(Element parent, Node start, Node end) {
        if (start == null || end == null) {
            return;
        }
        if (start.parent == parent && end.parent == parent) {
            clearRangeContent(parent, start, end);
        }
        unlinkInternal(parent, start);
        unlinkInternal(parent, end);
    }

    static void unlinkInternal(Element parent, Node node) {
        if (node == null) {
            return;
        }
        if (node.parent != null) {
            node.parent.unlinkChild(node);
        }
        node.markRemovedAndCleanupSubtree();
    }

    /**
     * Moves the contiguous sibling range {@code [start, end]} (including both internal boundaries
     * and any nested internal boundaries) before {@code target}, emitting {@code INSERT_BEFORE}
     * only for real nodes in forward order.
     */
    static void moveRangeBefore(Element parent, Node start, Node end, Node target) {
        Signal.checkUiThread();
        if (start == null || end == null) {
            return;
        }
        if (start.parent != parent || end.parent != parent) {
            return;
        }
        Node actualTarget = (target != null && target.parent == parent) ? target : null;
        if (end.nextSibling == actualTarget) {
            return;
        }
        // Guard against pointer cycles if `actualTarget` lies inside `[start, end]`.
        if (actualTarget != null) {
            for (Node check = start; check != null; check = check.nextSibling) {
                if (check == actualTarget) {
                    return;
                }
                if (check == end) {
                    break;
                }
            }
        }

        // Unlink `[start, end]` from the Java sibling chain FIRST so resolving the native anchor
        // for `actualTarget` skips past empty sibling ranges instead of hitting a node inside
        // `[start, end]` itself.
        Node before = start.prevSibling;
        Node after = end.nextSibling;
        if (before != null) {
            before.nextSibling = after;
        } else {
            parent.firstChild = after;
        }
        if (after != null) {
            after.prevSibling = before;
        } else {
            parent.lastChild = before;
        }
        start.prevSibling = null;
        end.nextSibling = null;

        int nativeTarget = resolveNativeAnchor(parent, actualTarget);

        Node node = start.nextSibling;
        while (node != null && node != end) {
            if (!node.isInternal() && node.parent == parent && !node.isRemoved()
                    && node.id() != nativeTarget) {
                commandBuffer.insertBefore(parent.id(), node.id(), nativeTarget);
            }
            node = node.nextSibling;
        }

        Node targetPrev = actualTarget == null ? parent.lastChild : actualTarget.prevSibling;
        start.prevSibling = targetPrev;
        end.nextSibling = actualTarget;
        if (targetPrev != null) {
            targetPrev.nextSibling = start;
        } else {
            parent.firstChild = start;
        }
        if (actualTarget != null) {
            actualTarget.prevSibling = end;
        } else {
            parent.lastChild = end;
        }
    }

    static void emitClearChildren(int parentId) {
        Signal.checkUiThread();
        commandBuffer.clearChildren(parentId);
    }

    static void emitRecreateAnchor(Element parent, Node anchor) {
        Signal.checkUiThread();
        commandBuffer.createAnchor(anchor.id());
        commandBuffer.appendChild(parent.id(), anchor.id());
    }

    private static boolean canFastClearEach(Element parent, Node anchor, Node rangeStart, Node rangeEnd) {
        if (rangeStart == null || rangeEnd == null
                || rangeStart.parent != parent || rangeEnd.parent != parent) {
            return false;
        }
        if (anchor != null && !anchor.isInternal() && !(anchor instanceof AnchorNode)) {
            return false;
        }
        boolean insideItems = false;
        boolean sawEnd = false;
        for (Node node = parent.firstChild; node != null; node = node.nextSibling) {
            if (node == rangeStart) {
                insideItems = true;
                continue;
            }
            if (node == rangeEnd) {
                if (!insideItems) {
                    return false;
                }
                insideItems = false;
                sawEnd = true;
                continue;
            }
            if (node.isInternal() || node == anchor || insideItems) {
                continue;
            }
            return false;
        }
        return sawEnd;
    }

    private static boolean isImmediatelyBefore(Element parent, Node node, Node anchor) {
        if (node == null || node.parent != parent) {
            return false;
        }
        if (anchor == null) {
            return node.nextSibling == null;
        }
        return anchor.parent == parent && node.nextSibling == anchor;
    }

    static void emitRemoveNode(int nodeId) {
        Signal.checkUiThread();
        commandBuffer.removeNode(nodeId);
    }

    static void emitSetText(int nodeId, String text) {
        Signal.checkUiThread();
        commandBuffer.setText(nodeId, text);
    }

    static void emitSetClass(int nodeId, String className) {
        Signal.checkUiThread();
        commandBuffer.setClass(nodeId, className);
    }

    static void emitSetAttr(int nodeId, String key, String value) {
        Signal.checkUiThread();
        commandBuffer.setAttr(nodeId, key, value);
    }

    static void emitRemoveAttr(int nodeId, String key) {
        Signal.checkUiThread();
        commandBuffer.removeAttr(nodeId, key);
    }

    static void emitRegisterEvent(int nodeId, byte eventType, int callbackId) {
        Signal.checkUiThread();
        commandBuffer.registerEvent(nodeId, eventType, callbackId);
    }

    static void emitUnregisterEvent(int nodeId, byte eventType) {
        Signal.checkUiThread();
        commandBuffer.unregisterEvent(nodeId, eventType);
    }

    // ---- Internal helper types ----

    private record DuplicateKey(Object key, int occurrence) {}

    private static final class EachEntry<T> {
        final Owner owner;
        final State<T> itemState;
        final State<Integer> indexState;
        final AnchorNode startAnchor;
        final AnchorNode endAnchor;
        EachEntry<T> prevEntry;
        EachEntry<T> nextEntry;

        EachEntry(
                Owner owner,
                State<T> itemState,
                State<Integer> indexState,
                AnchorNode startAnchor,
                AnchorNode endAnchor
        ) {
            this.owner = owner;
            this.itemState = itemState;
            this.indexState = indexState;
            this.startAnchor = startAnchor;
            this.endAnchor = endAnchor;
        }
    }

    private static final class EachList<T> {
        EachEntry<T> head;
        EachEntry<T> tail;

        void clear() {
            head = null;
            tail = null;
        }

        void insertBefore(EachEntry<T> entry, EachEntry<T> before) {
            if (before == null) {
                EachEntry<T> last = tail;
                entry.prevEntry = last;
                entry.nextEntry = null;
                if (last != null) {
                    last.nextEntry = entry;
                } else {
                    head = entry;
                }
                tail = entry;
            } else {
                EachEntry<T> prev = before.prevEntry;
                entry.prevEntry = prev;
                entry.nextEntry = before;
                before.prevEntry = entry;
                if (prev != null) {
                    prev.nextEntry = entry;
                } else {
                    head = entry;
                }
            }
        }

        void unlink(EachEntry<T> entry) {
            EachEntry<T> prev = entry.prevEntry;
            EachEntry<T> next = entry.nextEntry;
            if (prev != null) {
                prev.nextEntry = next;
            } else if (head == entry) {
                head = next;
            }
            if (next != null) {
                next.prevEntry = prev;
            } else if (tail == entry) {
                tail = prev;
            }
            entry.prevEntry = null;
            entry.nextEntry = null;
        }

        void moveBefore(EachEntry<T> first, EachEntry<T> last, EachEntry<T> before) {
            if (last.nextEntry == before) {
                return;
            }
            EachEntry<T> prev = first.prevEntry;
            EachEntry<T> next = last.nextEntry;
            if (prev != null) {
                prev.nextEntry = next;
            } else {
                head = next;
            }
            if (next != null) {
                next.prevEntry = prev;
            } else {
                tail = prev;
            }

            if (before != null) {
                EachEntry<T> beforePrev = before.prevEntry;
                first.prevEntry = beforePrev;
                last.nextEntry = before;
                before.prevEntry = last;
                if (beforePrev != null) {
                    beforePrev.nextEntry = first;
                } else {
                    head = first;
                }
            } else {
                EachEntry<T> lastExisting = tail;
                first.prevEntry = lastExisting;
                last.nextEntry = null;
                if (lastExisting != null) {
                    lastExisting.nextEntry = first;
                } else {
                    head = first;
                }
                tail = last;
            }
        }
    }

    private static final class MountRegion {
        final Element targetParent;
        final List<Node> nodes = new ArrayList<>();

        MountRegion(Element targetParent) {
            this.targetParent = targetParent;
        }

        void recordNode(Node node) {
            if (!nodes.contains(node)) {
                nodes.add(node);
            }
        }

        void removeAll() {
            for (Node node : nodes) {
                node.remove();
            }
            nodes.clear();
        }
    }
}
