package dev.jui.signal;

import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.function.Supplier;

/**
 * Reactive side effect that executes immediately, dynamically re-tracks dependencies on every run,
 * cleans up prior subscriptions/cleanups before re-running, and auto-registers with the current {@link Owner}.
 */
public final class Effect implements ReactiveObserver {
    /**
     * Compatibility holder exposing the phase constants under {@code Effect.EffectPhase}.
     */
    public static final class EffectPhase {
        public static final dev.jui.signal.EffectPhase RENDER = dev.jui.signal.EffectPhase.RENDER;
        public static final dev.jui.signal.EffectPhase USER = dev.jui.signal.EffectPhase.USER;

        private EffectPhase() {}
    }

    private final long id;
    private final dev.jui.signal.EffectPhase phase;
    private final Runnable fn;
    private final Map<ReactiveSource, Long> dependencies = new LinkedHashMap<>();
    private final Owner runOwner;
    private Set<ReactiveSource> touchedDependencies;

    private boolean hasRun;
    private boolean pending;
    private boolean disposed;

    Effect(Runnable fn) {
        this(fn, dev.jui.signal.EffectPhase.USER);
    }

    Effect(Runnable fn, dev.jui.signal.EffectPhase phase) {
        this(fn, phase, false);
    }

    Effect(Runnable fn, dev.jui.signal.EffectPhase phase, boolean deferInitialRun) {
        ReactiveRuntime.checkUiThread();
        this.id = ReactiveRuntime.nextEffectId();
        this.phase = Objects.requireNonNull(phase, "phase");
        this.fn = Objects.requireNonNull(fn, "fn");

        Owner current = ReactiveRuntime.currentOwner();
        this.runOwner = current != null ? new Owner(current) : new Owner(null);
        if (current != null) {
            current.onCleanup(this::dispose);
        }

        if (deferInitialRun) {
            ReactiveRuntime.enqueueDeferredEffect(this);
        } else {
            execute(false);
        }
    }

    Effect(Supplier<Runnable> fn) {
        this(fn, dev.jui.signal.EffectPhase.USER);
    }

    Effect(Supplier<Runnable> fn, dev.jui.signal.EffectPhase phase) {
        this(wrapSupplier(fn), phase, false);
    }

    Effect(Supplier<Runnable> fn, dev.jui.signal.EffectPhase phase, boolean deferInitialRun) {
        this(wrapSupplier(fn), phase, deferInitialRun);
    }

    private static Runnable wrapSupplier(Supplier<Runnable> fn) {
        Objects.requireNonNull(fn, "fn");
        return () -> {
            Runnable cleanup = fn.get();
            if (cleanup != null) {
                Owner owner = ReactiveRuntime.currentOwner();
                if (owner != null) {
                    owner.onCleanup(cleanup);
                } else {
                    cleanup.run();
                }
            }
        };
    }

    long id() {
        return id;
    }

    public dev.jui.signal.EffectPhase phase() {
        return phase;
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
        execute(true);
        return true;
    }

    private void execute(boolean reportToBoundary) {
        if (disposed) {
            return;
        }
        ReactiveRuntime.checkUiThread();
        runOwner.clearChildrenAndCleanups();

        Set<ReactiveSource> touched = new LinkedHashSet<>();
        this.touchedDependencies = touched;
        ReactiveObserver prevObserver = ReactiveRuntime.swapObserver(this);
        Owner prevOwner = ReactiveRuntime.swapOwner(runOwner);
        Throwable failure = null;
        try {
            fn.run();
        } catch (Throwable t) {
            failure = t;
        } finally {
            this.touchedDependencies = null;
            ReactiveRuntime.swapOwner(prevOwner);
            ReactiveRuntime.swapObserver(prevObserver);
        }
        if (failure != null) {
            if (!reportToBoundary || !runOwner.reportError(failure)) {
                if (failure instanceof RuntimeException runtime) {
                    throw runtime;
                }
                if (failure instanceof Error error) {
                    throw error;
                }
                throw new RuntimeException(failure);
            }
            return;
        }
        pruneUntouchedDependencies(touched);
        hasRun = true;
    }

    @Override
    public void track(ReactiveSource source) {
        if (disposed) {
            return;
        }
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
        ReactiveRuntime.checkUiThread();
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
}
