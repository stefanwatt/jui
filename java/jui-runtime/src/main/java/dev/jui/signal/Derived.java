package dev.jui.signal;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.function.Supplier;

/**
 * Lazy, memoized computed signal with automatic dependency tracking and glitch-free staleness propagation.
 */
public final class Derived<T> implements ReactiveSource, ReactiveObserver {
    private enum Status {
        DIRTY,
        CHECK,
        CLEAN
    }

    private final Supplier<T> compute;
    private final Set<ReactiveObserver> subscribers = new LinkedHashSet<>();
    private final Map<ReactiveSource, Long> dependencies = new LinkedHashMap<>();

    private Status status = Status.DIRTY;
    private boolean initialized;
    private boolean computing;
    private T value;
    private long version;

    Derived(Supplier<T> compute) {
        this.compute = Objects.requireNonNull(compute, "compute");
    }

    /**
     * Returns the up-to-date computed value, recomputing lazily only when dependencies have changed,
     * and subscribes the active observer (if any).
     */
    public T get() {
        if (computing) {
            throw new IllegalStateException("Circular dependency detected in Derived signal");
        }
        updateIfNeeded();
        ReactiveRuntime.track(this);
        return value;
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
    public void track(ReactiveSource source) {
        if (!dependencies.containsKey(source)) {
            source.addSubscriber(this);
        }
        dependencies.put(source, source.version());
    }

    @Override
    public void onDependencyDirty() {
        if (status != Status.DIRTY) {
            status = Status.DIRTY;
            propagateCheck();
        }
    }

    @Override
    public void onDependencyCheck() {
        if (status == Status.CLEAN) {
            status = Status.CHECK;
            propagateCheck();
        }
    }

    @Override
    public void updateIfNeeded() {
        if (status == Status.CLEAN) {
            return;
        }
        if (status == Status.CHECK) {
            if (anyDependencyChanged()) {
                status = Status.DIRTY;
            } else {
                status = Status.CLEAN;
                return;
            }
        }
        if (status == Status.DIRTY) {
            recompute();
        }
    }

    private void recompute() {
        clearDependencies();
        ReactiveObserver prevObserver = ReactiveRuntime.swapObserver(this);
        computing = true;
        T next;
        try {
            next = compute.get();
        } finally {
            computing = false;
            ReactiveRuntime.swapObserver(prevObserver);
        }
        if (!initialized || !Objects.equals(this.value, next)) {
            this.value = next;
            this.initialized = true;
            this.version++;
        }
        this.status = Status.CLEAN;
    }

    private boolean anyDependencyChanged() {
        for (Map.Entry<ReactiveSource, Long> entry : dependencies.entrySet()) {
            ReactiveSource source = entry.getKey();
            source.updateIfNeeded();
            if (source.version() != entry.getValue()) {
                return true;
            }
        }
        return false;
    }

    private void clearDependencies() {
        if (dependencies.isEmpty()) {
            return;
        }
        for (ReactiveSource source : dependencies.keySet()) {
            source.removeSubscriber(this);
        }
        dependencies.clear();
    }

    private void propagateCheck() {
        if (subscribers.isEmpty()) {
            return;
        }
        List<ReactiveObserver> snapshot = new ArrayList<>(subscribers);
        for (ReactiveObserver subscriber : snapshot) {
            subscriber.onDependencyCheck();
        }
    }
}
