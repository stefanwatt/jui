package dev.jui.signal;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.Iterator;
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
    private Set<ReactiveSource> touchedDependencies;
    private T value;
    private Throwable error;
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
        Throwable failure = error;
        if (failure != null) {
            throwUnchecked(failure);
        }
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
        if (subscribers.isEmpty()) {
            // This derived is no longer observed by anything: disconnect from upstream sources so
            // disposed {#if}/{#each} subtrees do not leak subscriptions into ancestor State nodes.
            clearDependencies();
            status = Status.DIRTY;
            error = null;
        }
    }

    @Override
    public void track(ReactiveSource source) {
        if (touchedDependencies != null) {
            touchedDependencies.add(source);
        }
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
        Set<ReactiveSource> touched = new LinkedHashSet<>();
        this.touchedDependencies = touched;
        ReactiveObserver prevObserver = ReactiveRuntime.swapObserver(this);
        computing = true;
        T next = null;
        Throwable failure = null;
        try {
            next = compute.get();
        } catch (Throwable t) {
            failure = t;
        } finally {
            computing = false;
            this.touchedDependencies = null;
            ReactiveRuntime.swapObserver(prevObserver);
        }

        // Keep existing subscriptions alive during recompute (avoiding transient disconnects) and
        // only remove dependencies that were not read this time.
        pruneUntouchedDependencies(touched);

        if (failure != null) {
            // Keep any dependencies tracked before the failure so a future dependency change retries,
            // and cache the failure while dependencies remain unchanged.
            this.error = failure;
            this.version++;
            this.status = Status.CLEAN;
            return;
        }

        boolean hadError = this.error != null;
        this.error = null;
        if (!initialized || hadError || !Objects.equals(this.value, next)) {
            this.value = next;
            this.initialized = true;
            this.version++;
        }
        this.status = Status.CLEAN;
    }

    private static void throwUnchecked(Throwable failure) {
        if (failure instanceof Error e) {
            throw e;
        }
        if (failure instanceof RuntimeException re) {
            throw re;
        }
        throw new RuntimeException(failure);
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

    private void pruneUntouchedDependencies(Set<ReactiveSource> touched) {
        if (dependencies.isEmpty()) {
            return;
        }
        Iterator<Map.Entry<ReactiveSource, Long>> it = dependencies.entrySet().iterator();
        while (it.hasNext()) {
            Map.Entry<ReactiveSource, Long> entry = it.next();
            if (!touched.contains(entry.getKey())) {
                entry.getKey().removeSubscriber(this);
                it.remove();
            }
        }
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
