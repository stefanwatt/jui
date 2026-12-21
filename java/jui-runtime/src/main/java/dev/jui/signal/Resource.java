package dev.jui.signal;

import dev.jui.App;
import java.util.Objects;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.concurrent.ExecutionException;
import java.util.function.Supplier;

/**
 * Small reactive async data-loading helper exposing {@link #loading()}, {@link #data()},
 * {@link #error()}, and {@link #reload()} over {@link CompletableFuture}.
 *
 * <p>Each {@link #reload()} starts a fresh request, cancels the previously in-flight future, and
 * ignores stale completions from superseded requests. Completion callbacks run safely on the UI
 * thread (inline when already on the UI thread or when no UI thread is bound; otherwise via
 * {@link App#dispatch(Runnable)}).
 */
public final class Resource<T> {
    private final Supplier<? extends CompletableFuture<T>> loader;
    private final State<Boolean> loading = Signal.state(false);
    private final State<T> data = Signal.state(null);
    private final State<Throwable> error = Signal.state(null);

    private long requestToken;
    private CompletableFuture<T> inFlight;

    public Resource(Supplier<? extends CompletableFuture<T>> loader) {
        this(loader, false);
    }

    public Resource(Supplier<? extends CompletableFuture<T>> loader, boolean loadImmediately) {
        this.loader = Objects.requireNonNull(loader, "loader");
        Owner owner = Signal.currentOwner();
        if (owner != null) {
            owner.onCleanup(this::dispose);
        }
        if (loadImmediately) {
            reload();
        }
    }

    /**
     * Cancels any in-flight request and ignores all future completions. Registered automatically on
     * the enclosing reactive {@link Owner} if one is active at construction time.
     */
    public void dispose() {
        Signal.checkUiThread();
        ++requestToken;
        CompletableFuture<T> previous = inFlight;
        inFlight = null;
        if (previous != null && !previous.isDone()) {
            previous.cancel(true);
        }
        Signal.batch(() -> loading.set(false));
    }

    public static <T> Resource<T> create(Supplier<? extends CompletableFuture<T>> loader) {
        return new Resource<>(loader);
    }

    public boolean loading() {
        return Boolean.TRUE.equals(loading.get());
    }

    public T data() {
        return data.get();
    }

    public Throwable error() {
        return error.get();
    }

    /**
     * Starts a new request, cancelling any still-pending prior request and discarding its result.
     */
    public CompletableFuture<T> reload() {
        Signal.checkUiThread();
        long token = ++requestToken;

        CompletableFuture<T> previous = inFlight;
        inFlight = null;
        if (previous != null && !previous.isDone()) {
            previous.cancel(true);
        }

        CompletableFuture<T> next;
        try {
            next = loader.get();
            if (next == null) {
                next = CompletableFuture.completedFuture(null);
            }
        } catch (Throwable t) {
            Throwable cause = unwrap(t);
            Signal.batch(() -> {
                loading.set(false);
                error.set(cause);
            });
            return CompletableFuture.failedFuture(t);
        }

        inFlight = next;
        if (next.isDone()) {
            final CompletableFuture<T> doneFuture = next;
            Signal.batch(() -> applyCompletion(
                    token, doneFuture, doneFuture.isCompletedExceptionally() ? null : doneFuture.resultNow(), null, true));
            return next;
        }

        final CompletableFuture<T> current = next;
        Signal.batch(() -> {
            error.set(null);
            loading.set(true);
        });
        current.whenComplete((value, failure) -> App.dispatch(
                () -> applyCompletion(token, current, value, failure, false)));
        return current;
    }

    private void applyCompletion(long token, CompletableFuture<T> source, T value, Throwable failure, boolean done) {
        if (token != requestToken) {
            return;
        }
        Throwable resolved = failure;
        T resolvedValue = value;
        if (done) {
            if (source.isCompletedExceptionally()) {
                try {
                    source.join();
                } catch (Throwable t) {
                    resolved = t;
                }
            } else {
                resolvedValue = source.resultNow();
            }
        }
        if (inFlight == source) {
            inFlight = null;
        }
        final Throwable finalErr = resolved;
        final T finalVal = resolvedValue;
        Signal.batch(() -> {
            if (finalErr != null) {
                loading.set(false);
                error.set(unwrap(finalErr));
                return;
            }
            data.set(finalVal);
            error.set(null);
            loading.set(false);
        });
    }

    private static Throwable unwrap(Throwable err) {
        Throwable current = err;
        while ((current instanceof CompletionException || current instanceof ExecutionException)
                && current.getCause() != null) {
            current = current.getCause();
        }
        return current;
    }
}
