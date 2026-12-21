package dev.jui.context;

import java.util.Objects;

/**
 * Typed key identifying a value stored in the hierarchical component {@link Context}.
 *
 * <p>Create keys with {@link Context#create()} or {@link Context#create(String)}. Keys are compared
 * by identity so unrelated components cannot accidentally collide on the same key name.
 */
public final class ContextKey<T> {
    private final String name;

    ContextKey(String name) {
        this.name = name;
    }

    /**
     * Optional descriptive name used in error messages and {@link #toString()}.
     */
    public String name() {
        return name;
    }

    /**
     * Creates a new typed key with the given descriptive name.
     */
    public static <T> ContextKey<T> create(String name) {
        return new ContextKey<>(Objects.requireNonNull(name, "name"));
    }

    @Override
    public String toString() {
        return name == null ? "ContextKey" : "ContextKey(" + name + ")";
    }
}
