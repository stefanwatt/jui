package dev.jui.signal;

import java.util.Objects;
import java.util.function.Consumer;
import java.util.function.Supplier;

/**
 * Public entry point for JUI's fine-grained reactive signal system.
 */
public final class Signal {
    private Signal() {}

    public static <T> State<T> state(T initial) {
        return new State<>(initial);
    }

    public static <T> Derived<T> derived(Supplier<T> compute) {
        return new Derived<>(compute);
    }

    public static Effect effect(Runnable fn) {
        return new Effect(fn);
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
     * Resets global reactive scheduler state (for deterministic unit tests).
     */
    public static void resetForTesting() {
        ReactiveRuntime.resetForTesting();
    }
}
