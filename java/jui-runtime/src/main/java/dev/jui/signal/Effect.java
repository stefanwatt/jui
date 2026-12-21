package dev.jui.signal;

import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Objects;

/**
 * Reactive side effect that executes immediately, dynamically re-tracks dependencies on every run,
 * cleans up prior subscriptions/cleanups before re-running, and auto-registers with the current {@link Owner}.
 */
public final class Effect implements ReactiveObserver {
    private final long id;
    private final Runnable fn;
    private final Map<ReactiveSource, Long> dependencies = new LinkedHashMap<>();
    private final Owner runOwner = new Owner(null);

    private boolean hasRun;
    private boolean pending;
    private boolean disposed;

    Effect(Runnable fn) {
        this.id = ReactiveRuntime.nextEffectId();
        this.fn = Objects.requireNonNull(fn, "fn");

        Owner current = ReactiveRuntime.currentOwner();
        if (current != null) {
            current.onCleanup(this::dispose);
        }

        execute();
    }

    long id() {
        return id;
    }

    boolean isDisposed() {
        return disposed;
    }

    boolean markPending() {
        if (pending || disposed) {
            return false;
        }
        pending = true;
        return true;
    }

    /**
     * Executes this effect if it is still alive and at least one tracked dependency changed version.
     *
     * @return {@code true} if the effect actually executed
     */
    boolean flush() {
        pending = false;
        if (disposed) {
            return false;
        }
        if (hasRun && !anyDependencyChanged()) {
            return false;
        }
        execute();
        return true;
    }

    private void execute() {
        if (disposed) {
            return;
        }
        runOwner.clearChildrenAndCleanups();
        clearDependencies();

        ReactiveObserver prevObserver = ReactiveRuntime.swapObserver(this);
        Owner prevOwner = ReactiveRuntime.swapOwner(runOwner);
        try {
            fn.run();
        } finally {
            ReactiveRuntime.swapOwner(prevOwner);
            ReactiveRuntime.swapObserver(prevObserver);
        }
        hasRun = true;
    }

    @Override
    public void track(ReactiveSource source) {
        if (disposed) {
            return;
        }
        if (!dependencies.containsKey(source)) {
            source.addSubscriber(this);
        }
        dependencies.put(source, source.version());
    }

    @Override
    public void onDependencyDirty() {
        ReactiveRuntime.scheduleEffect(this);
    }

    @Override
    public void onDependencyCheck() {
        ReactiveRuntime.scheduleEffect(this);
    }

    /**
     * Permanently stops this effect, removes all signal subscriptions, and runs any registered cleanups.
     */
    public void dispose() {
        if (disposed) {
            return;
        }
        disposed = true;
        pending = false;
        clearDependencies();
        runOwner.dispose();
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
}
