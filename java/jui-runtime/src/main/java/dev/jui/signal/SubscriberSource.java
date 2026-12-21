package dev.jui.signal;

import dev.jui.App;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Objects;
import java.util.Set;
import java.util.function.Function;

/**
 * Ref-counted reactive source backing {@link Signal#createSubscriber(Function)}.
 *
 * <p>External work starts when the first reactive observer tracks this source and stops when the
 * last observer detaches. The stop cleanup is deferred until the end of the current reactive
 * flush/batch so transient re-tracks (for example effects re-running or branches swapping) do not
 * churn the underlying subscription.
 */
final class SubscriberSource implements ReactiveSource {
    private final Function<Runnable, Runnable> start;
    private final Set<ReactiveObserver> subscribers = new LinkedHashSet<>();
    private final Runnable update = this::bumpVersion;

    private long version;
    private boolean active;
    private Runnable cleanup;

    SubscriberSource(Function<Runnable, Runnable> start) {
        this.start = Objects.requireNonNull(start, "start");
    }

    /**
     * Reads the current subscription version, registering the active observer (if any) as a
     * subscriber and starting the external source on the first tracked read.
     */
    void subscribe() {
        ReactiveRuntime.track(this);
    }

    private void bumpVersion() {
        if (!ReactiveRuntime.isUiThread()) {
            App.dispatch(this::bumpVersion);
            return;
        }
        version++;
        if (subscribers.isEmpty()) {
            return;
        }
        List<ReactiveObserver> snapshot = new ArrayList<>(subscribers);
        for (ReactiveObserver observer : snapshot) {
            observer.onDependencyDirty();
        }
        ReactiveRuntime.flushIfNeeded();
    }

    private void startIfNeeded() {
        if (active || subscribers.isEmpty()) {
            return;
        }
        active = true;
        ReactiveObserver prevObserver = ReactiveRuntime.swapObserver(null);
        Owner prevOwner = ReactiveRuntime.swapOwner(null);
        try {
            cleanup = start.apply(update);
        } catch (Throwable t) {
            active = false;
            cleanup = null;
            throw t;
        } finally {
            ReactiveRuntime.swapOwner(prevOwner);
            ReactiveRuntime.swapObserver(prevObserver);
        }
    }

    private void stopIfIdle() {
        if (!active || !subscribers.isEmpty()) {
            return;
        }
        active = false;
        Runnable c = cleanup;
        cleanup = null;
        if (c != null) {
            c.run();
        }
    }

    @Override
    public long version() {
        return version;
    }

    @Override
    public void addSubscriber(ReactiveObserver observer) {
        if (subscribers.add(observer)) {
            try {
                startIfNeeded();
            } catch (Throwable t) {
                subscribers.remove(observer);
                throw t;
            }
        }
    }

    @Override
    public void removeSubscriber(ReactiveObserver observer) {
        if (!subscribers.remove(observer)) {
            return;
        }
        if (subscribers.isEmpty()) {
            ReactiveRuntime.deferUntilEndOfFlush(this::stopIfIdle);
        }
    }

    @Override
    public void updateIfNeeded() {
        // Version is updated eagerly by the external `update` callback.
    }
}
