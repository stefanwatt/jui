package dev.jui.signal;

import java.util.Objects;
import java.util.function.BiPredicate;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.function.Supplier;

/**
 * Public entry point for JUI's fine-grained reactive signal system.
 */
public final class Signal {
    private Signal() {}

    public static <T> State<T> state(T initial) {
        return new State<>(initial);
    }

    /**
     * Creates a reactive state signal with a custom equality predicate. Values for which
     * {@code equals.test(oldValue, newValue)} returns {@code true} do not notify subscribers.
     */
    public static <T> State<T> state(T initial, BiPredicate<T, T> equals) {
        return new State<>(initial, equals);
    }

    public static <T> Derived<T> derived(Supplier<T> compute) {
        return new Derived<>(compute);
    }

    /**
     * Creates a {@link EffectPhase#USER} effect that executes immediately and re-runs after DOM
     * updates and render effects have been applied.
     *
     * <p>Lambda disambiguation: a void block lambda {@code () -> { ... }} selects this overload,
     * while a block lambda returning a cleanup {@code () -> { ...; return () -> cleanup(); }}
     * selects {@link #effect(Supplier)}.
     */
    public static Effect effect(Runnable fn) {
        return new Effect(fn, EffectPhase.USER);
    }

    /**
     * Creates a {@link EffectPhase#USER} effect whose body returns an optional cleanup {@link Runnable}.
     * The returned cleanup runs before the next re-run and when the effect is disposed.
     */
    public static Effect effect(Supplier<Runnable> fn) {
        return new Effect(Objects.requireNonNull(fn, "fn"), EffectPhase.USER);
    }

    /**
     * Creates a {@link EffectPhase#RENDER} effect used for template DOM bindings and control-flow blocks.
     * Render effects always flush before user effects.
     */
    public static Effect renderEffect(Runnable fn) {
        return new Effect(fn, EffectPhase.RENDER);
    }

    /**
     * Render-phase effect with cleanup support.
     */
    public static Effect renderEffect(Supplier<Runnable> fn) {
        return new Effect(Objects.requireNonNull(fn, "fn"), EffectPhase.RENDER);
    }

    /**
     * Creates a {@link EffectPhase#USER} effect whose first execution is deferred until the next
     * flush (after pending DOM commands commit). Used by {@code Lifecycle.onMount(...)}.
     */
    public static Effect deferredEffect(Runnable fn) {
        return new Effect(Objects.requireNonNull(fn, "fn"), EffectPhase.USER, true);
    }

    /**
     * Deferred user-phase effect with cleanup supplier support.
     */
    public static Effect deferredEffect(Supplier<Runnable> fn) {
        return new Effect(Objects.requireNonNull(fn, "fn"), EffectPhase.USER, true);
    }

    /**
     * Alias for {@link #renderEffect(Runnable)} (mirrors {@code $effect.pre(...)}).
     */
    public static Effect effectPre(Runnable fn) {
        return renderEffect(fn);
    }

    /**
     * Alias for {@link #renderEffect(Supplier)}.
     */
    public static Effect effectPre(Supplier<Runnable> fn) {
        return renderEffect(fn);
    }

    /**
     * Registers a cleanup callback on the currently active {@link Owner} (effect run owner or root).
     * Throws if called outside an active ownership scope.
     */
    public static void onCleanup(Runnable fn) {
        Objects.requireNonNull(fn, "fn");
        Owner owner = ReactiveRuntime.currentOwner();
        if (owner == null) {
            throw new IllegalStateException(
                    "Signal.onCleanup(...) must be called inside an active Owner "
                            + "(e.g. within Signal.effect(...), Signal.effectRoot(...), or a mounted component)");
        }
        owner.onCleanup(fn);
    }

    /**
     * Creates a detached effect root owner, executes {@code fn} with the disposal handle and root
     * owner active (untracked), and returns the disposal handle.
     */
    public static Owner effectRoot(Consumer<Runnable> fn) {
        Objects.requireNonNull(fn, "fn");
        Owner root = new Owner(null);
        Runnable dispose = root::dispose;
        ReactiveObserver prevObserver = ReactiveRuntime.swapObserver(null);
        Owner prevOwner = ReactiveRuntime.swapOwner(root);
        try {
            fn.accept(dispose);
        } finally {
            ReactiveRuntime.swapOwner(prevOwner);
            ReactiveRuntime.swapObserver(prevObserver);
        }
        return root;
    }

    /**
     * Convenience overload of {@link #effectRoot(Consumer)} for no-argument setup lambdas.
     */
    public static Owner effectRoot(Runnable fn) {
        Objects.requireNonNull(fn, "fn");
        return effectRoot(dispose -> fn.run());
    }

    /**
     * Batches multiple signal writes so dependent effects run once at the end of the outermost batch,
     * followed by a single DOM flush.
     */
    public static void batch(Runnable fn) {
        Objects.requireNonNull(fn, "fn");
        ReactiveRuntime.beginBatch();
        try {
            fn.run();
        } finally {
            ReactiveRuntime.endBatch();
        }
    }

    /**
     * Forces any pending reactive effects and DOM commands to flush immediately, even inside a batch.
     */
    public static void flushSync() {
        ReactiveRuntime.flushSync();
    }

    /**
     * Flushes pending reactive effects if any are scheduled (without forcing an unrelated DOM flush).
     */
    public static void flushPendingEffects() {
        ReactiveRuntime.flushIfNeeded();
    }

    /**
     * Executes {@code fn} as a batch and then synchronously flushes pending effects and DOM commands.
     */
    public static void flushSync(Runnable fn) {
        Objects.requireNonNull(fn, "fn");
        ReactiveRuntime.beginBatch();
        try {
            fn.run();
        } finally {
            ReactiveRuntime.endBatch();
        }
        ReactiveRuntime.flushSync();
    }

    /**
     * Creates a ref-counted external subscription bridge.
     *
     * <p>The returned {@code subscribe} runnable is called inside a reactive effect/derived read
     * to register a dependency on the subscription. When the first reactive observer starts
     * tracking it, {@code start} is invoked with an {@code update} callback; calling that callback
     * bumps the subscription's version and schedules dependent effects. When the last observer
     * detaches, the cleanup runnable returned by {@code start} is invoked at the end of the current
     * reactive flush/batch so transient re-tracks do not churn the underlying resource.
     */
    public static Runnable createSubscriber(Function<Runnable, Runnable> start) {
        SubscriberSource source = new SubscriberSource(start);
        return source::subscribe;
    }

    /**
     * Returns {@code true} when an active reactive observer (effect or derived) is currently tracking reads.
     */
    public static boolean tracking() {
        return ReactiveRuntime.isTracking();
    }

    /**
     * Creates a detached root {@link Owner}, executes {@code fn} inside it (untracked), and returns the owner.
     */
    public static Owner createRoot(Consumer<Owner> fn) {
        Objects.requireNonNull(fn, "fn");
        Owner root = new Owner(null);
        ReactiveObserver prevObserver = ReactiveRuntime.swapObserver(null);
        Owner prevOwner = ReactiveRuntime.swapOwner(root);
        try {
            fn.accept(root);
        } finally {
            ReactiveRuntime.swapOwner(prevOwner);
            ReactiveRuntime.swapObserver(prevObserver);
        }
        return root;
    }

    /**
     * Creates a new child {@link Owner} attached to the currently active owner (or a standalone root if none).
     */
    public static Owner createChildOwner() {
        return new Owner(ReactiveRuntime.currentOwner());
    }

    /**
     * Returns the currently active {@link Owner}, or {@code null} if outside any ownership scope.
     */
    public static Owner currentOwner() {
        return ReactiveRuntime.currentOwner();
    }

    /**
     * Executes {@code fn} without tracking any signal reads in the enclosing observer.
     */
    public static <T> T untracked(Supplier<T> fn) {
        Objects.requireNonNull(fn, "fn");
        ReactiveObserver prevObserver = ReactiveRuntime.swapObserver(null);
        try {
            return fn.get();
        } finally {
            ReactiveRuntime.swapObserver(prevObserver);
        }
    }

    /**
     * Registers a post-flush callback invoked after reactive effects finish flushing (used by {@code Dom}).
     */
    public static void setPostFlushHook(Runnable hook) {
        ReactiveRuntime.setPostFlushHook(hook);
    }

    /**
     * Binds UI-thread confinement to the current thread.
     */
    public static void bindUiThread() {
        ReactiveRuntime.bindUiThread();
    }

    /**
     * Binds UI-thread confinement to a specific thread.
     */
    public static void bindUiThread(Thread thread) {
        ReactiveRuntime.bindUiThread(thread);
    }

    /**
     * Clears UI-thread confinement.
     */
    public static void unbindUiThread() {
        ReactiveRuntime.unbindUiThread();
    }

    /**
     * Validates that the current thread is the bound UI thread, if any.
     */
    public static void checkUiThread() {
        ReactiveRuntime.checkUiThread();
    }

    /**
     * Returns {@code true} when called on the bound UI thread, or when no UI thread is bound.
     */
    public static boolean isUiThread() {
        return ReactiveRuntime.isUiThread();
    }

    /**
     * Resets global reactive scheduler state (for deterministic unit tests).
     */
    public static void resetForTesting() {
        ReactiveRuntime.resetForTesting();
    }
}
