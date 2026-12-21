package dev.jui.context;

import dev.jui.signal.Owner;
import dev.jui.signal.Signal;
import java.util.Objects;
import java.util.Optional;

/**
 * Hierarchical component context for sharing values (theme, router, stores, ...) without prop drilling.
 *
 * <p>{@link #set} attaches a value to the currently active component {@link Owner}. {@link #get},
 * {@link #find}, and {@link #has} walk the active owner's parent chain, so arbitrarily nested
 * descendants can read values provided by an ancestor, while sibling components remain isolated.
 */
public final class Context {
    private Context() {}

    /**
     * Creates an anonymous typed context key.
     */
    public static <T> ContextKey<T> create() {
        return new ContextKey<>(null);
    }

    /**
     * Creates a typed context key with a descriptive name used in error messages.
     */
    public static <T> ContextKey<T> create(String name) {
        return ContextKey.create(name);
    }

    /**
     * Stores {@code value} for {@code key} on the currently active {@link Owner}.
     *
     * @throws IllegalStateException if called outside an active ownership scope
     */
    public static <T> void set(ContextKey<T> key, T value) {
        Objects.requireNonNull(key, "key");
        Objects.requireNonNull(value, "value");
        Owner owner = Signal.currentOwner();
        if (owner == null) {
            throw new IllegalStateException(
                    "Context.set(...) must be called inside an active Owner "
                            + "(e.g. within a mounted component); key=" + key);
        }
        owner.setContext(key, value);
    }

    /**
     * Returns the nearest ancestor-provided value for {@code key}.
     *
     * @throws IllegalStateException if there is no active owner or no value is available for {@code key}
     */
    public static <T> T get(ContextKey<T> key) {
        Objects.requireNonNull(key, "key");
        Owner owner = Signal.currentOwner();
        if (owner == null) {
            throw new IllegalStateException(
                    "Context.get(...) must be called inside an active Owner "
                            + "(e.g. within a mounted component); key=" + key);
        }
        return owner.findContext(key).orElseThrow(() -> new IllegalStateException(
                "No Context value found for " + key
                        + ". Provide it with Context.set(key, value) in this component or an ancestor."));
    }

    /**
     * Returns the nearest ancestor-provided value for {@code key}, or {@link Optional#empty()}.
     */
    public static <T> Optional<T> find(ContextKey<T> key) {
        Objects.requireNonNull(key, "key");
        Owner owner = Signal.currentOwner();
        if (owner == null) {
            return Optional.empty();
        }
        return owner.findContext(key);
    }

    /**
     * Returns {@code true} if {@code key} has a value available from the active owner or an ancestor.
     */
    public static <T> boolean has(ContextKey<T> key) {
        return find(key).isPresent();
    }
}
