package dev.jui.signal;

import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Objects;
import java.util.Set;
import java.util.function.BiPredicate;
import java.util.function.UnaryOperator;

/**
 * Mutable reactive signal holding a value of type {@code T}.
 */
public final class State<T> implements ReactiveSource {
    private T value;
    private long version;
    private final BiPredicate<T, T> equalsFn;
    private final Set<ReactiveObserver> subscribers = new LinkedHashSet<>();

    State(T initial) {
        this(initial, Objects::equals);
    }

    State(T initial, BiPredicate<T, T> equals) {
        this.value = initial;
        this.equalsFn = Objects.requireNonNull(equals, "equals");
    }

    /**
     * Reads the current value and subscribes the active observer (if any).
     */
    public T get() {
        ReactiveRuntime.track(this);
        return value;
    }

    /**
     * Updates the value. If the configured equality predicate considers old and new values equal,
     * no notifications are sent.
     */
    public void set(T value) {
        ReactiveRuntime.checkUiThread();
        if (equalsFn.test(this.value, value)) {
            return;
        }
        this.value = value;
        this.version++;
        notifySubscribers();
    }

    /**
     * Computes and stores a new value from the current value (without tracking a read dependency).
     *
     * @return the resulting value
     */
    public T update(UnaryOperator<T> updater) {
        ReactiveRuntime.checkUiThread();
        Objects.requireNonNull(updater, "updater");
        T next = updater.apply(this.value);
        set(next);
        return this.value;
    }

    /**
     * Silently synchronizes the pending value from an external parent source without notifying
     * subscribers (used by {@link Binding#fromReadOnly} so the read path itself can track the parent).
     */
    void syncExternal(T value) {
        if (equalsFn.test(this.value, value)) {
            return;
        }
        this.value = value;
        this.version++;
    }

    @Override
    public long version() {
        return version;
    }

    @Override
    public void addSubscriber(ReactiveObserver observer) {
        subscribers.add(observer);
    }

    @Override
    public void removeSubscriber(ReactiveObserver observer) {
        subscribers.remove(observer);
    }

    @Override
    public void updateIfNeeded() {
        // State is always up to date.
    }

    private void notifySubscribers() {
        if (subscribers.isEmpty()) {
            return;
        }
        List<ReactiveObserver> snapshot = new ArrayList<>(subscribers);
        for (ReactiveObserver observer : snapshot) {
            observer.onDependencyDirty();
        }
        ReactiveRuntime.flushIfNeeded();
    }
}
