package dev.jui.component;

import dev.jui.signal.Effect;
import dev.jui.signal.Owner;
import dev.jui.signal.Signal;
import java.util.Objects;
import java.util.function.Supplier;

/**
 * Component lifecycle hooks backed by the current component {@link Owner}.
 */
public final class Lifecycle {
    private Lifecycle() {}

    /**
     * Registers a one-shot user-phase effect that runs once, untracked, after the component's
     * initial DOM mount commits. Any cleanup returned by {@link #onMount(Supplier)} is registered
     * on the component {@link Owner}.
     */
    public static Effect onMount(Runnable fn) {
        Objects.requireNonNull(fn, "fn");
        Owner owner = requireOwner("Lifecycle.onMount");
        return Signal.deferredEffect(() -> Signal.untracked(() -> {
            fn.run();
            return null;
        }));
    }

    /**
     * Registers a one-shot user-phase effect that runs once, untracked, after the component's
     * initial DOM mount commits. The returned cleanup {@link Runnable} (if any) runs when the
     * component {@link Owner} is disposed.
     *
     * <p>Lambda disambiguation follows {@link Signal#effect(Supplier)}: a void block lambda
     * selects {@link #onMount(Runnable)}, while a lambda returning a cleanup selects this overload.
     */
    public static Effect onMount(Supplier<Runnable> fn) {
        Objects.requireNonNull(fn, "fn");
        Owner owner = requireOwner("Lifecycle.onMount");
        return Signal.deferredEffect(() -> Signal.untracked(() -> {
            Runnable cleanup = fn.get();
            if (cleanup != null) {
                owner.onCleanup(cleanup);
            }
            return null;
        }));
    }

    /**
     * Registers a teardown callback to run when the component {@link Owner} is disposed
     * (directly via {@link Signal#onCleanup(Runnable)}).
     */
    public static void onDestroy(Runnable fn) {
        Objects.requireNonNull(fn, "fn");
        Signal.onCleanup(fn);
    }

    private static Owner requireOwner(String api) {
        Owner owner = Signal.currentOwner();
        if (owner == null) {
            throw new IllegalStateException(
                    api + "(...) must be called inside an active Owner "
                            + "(e.g. within a mounted component)");
        }
        return owner;
    }
}
