package dev.jui.signal;

import dev.jui.component.MountHandle;
import dev.jui.context.ContextKey;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.Set;

/**
 * Hierarchical ownership scope for automatic disposal of effects, nested scopes, and DOM branches.
 */
public final class Owner implements Runnable, MountHandle {
    private final Owner parent;
    private final Set<Owner> children = new LinkedHashSet<>();
    private final List<Runnable> cleanups = new ArrayList<>();
    private Map<ContextKey<?>, Object> context;
    private ErrorHandler errorHandler;
    private boolean disposed;

    Owner(Owner parent) {
        this.parent = parent;
        if (parent != null) {
            if (parent.disposed) {
                this.disposed = true;
            } else {
                parent.children.add(this);
            }
        }
    }

    /**
     * Creates a child owner attached to this owner.
     */
    public Owner createChild() {
        return new Owner(this);
    }

    /**
     * Runs {@code fn} with this owner set as the active reactive owner. Unhandled exceptions are
     * routed to the nearest ancestor error boundary owner.
     */
    public void runWith(Runnable fn) {
        Objects.requireNonNull(fn, "fn");
        Owner prev = ReactiveRuntime.swapOwner(this);
        Throwable failure = null;
        try {
            fn.run();
        } catch (Throwable t) {
            failure = t;
        } finally {
            ReactiveRuntime.swapOwner(prev);
        }
        if (failure != null && !reportError(failure)) {
            rethrowUnchecked(failure);
        }
    }

    /**
     * Returns this owner's parent scope, or {@code null} for a root owner.
     */
    public Owner parent() {
        return parent;
    }

    /**
     * Attaches (or clears, when {@code null}) an error boundary handler to this owner.
     */
    public void setErrorHandler(ErrorHandler handler) {
        this.errorHandler = handler;
    }

    /**
     * Returns the error boundary handler attached to this owner, or {@code null}.
     */
    public ErrorHandler errorHandler() {
        return errorHandler;
    }

    /**
     * Walks this owner and its ancestors to find the nearest error boundary handler. Returns
     * {@code true} when a handler accepted the error, {@code false} when no boundary exists.
     */
    public boolean reportError(Throwable error) {
        Objects.requireNonNull(error, "error");
        for (Owner current = this; current != null; current = current.parent) {
            ErrorHandler handler = current.errorHandler;
            if (handler != null) {
                handler.handle(error, null);
                return true;
            }
        }
        return false;
    }

    /**
     * Reports an error starting at this owner's parent, bypassing this owner's own boundary handler.
     * Used when a boundary's fallback subtree fails so errors propagate outward instead of looping.
     */
    public boolean reportErrorToParent(Throwable error) {
        Owner p = this.parent;
        return p != null && p.reportError(error);
    }

    private static void rethrowUnchecked(Throwable t) {
        if (t instanceof RuntimeException runtime) {
            throw runtime;
        }
        if (t instanceof Error error) {
            throw error;
        }
        throw new RuntimeException(t);
    }

    /**
     * Registers a cleanup callback to run when this owner is disposed.
     */
    public void onCleanup(Runnable fn) {
        Objects.requireNonNull(fn, "fn");
        if (disposed) {
            fn.run();
            return;
        }
        cleanups.add(fn);
    }

    /**
     * Stores a context value directly on this owner. The backing map is allocated lazily on the
     * first call so components that never provide context pay zero allocation overhead.
     */
    public <T> void setContext(ContextKey<T> key, T value) {
        Objects.requireNonNull(key, "key");
        Objects.requireNonNull(value, "value");
        if (context == null) {
            context = new LinkedHashMap<>();
        }
        context.put(key, value);
    }

    /**
     * Finds the nearest value for {@code key} on this owner or any ancestor owner.
     */
    @SuppressWarnings("unchecked")
    public <T> Optional<T> findContext(ContextKey<T> key) {
        Objects.requireNonNull(key, "key");
        for (Owner current = this; current != null; current = current.parent) {
            if (current.context != null && current.context.containsKey(key)) {
                return Optional.ofNullable((T) current.context.get(key));
            }
        }
        return Optional.empty();
    }

    /**
     * Returns whether this owner or any ancestor provides {@code key}.
     */
    public <T> boolean hasContext(ContextKey<T> key) {
        return findContext(key).isPresent();
    }

    /**
     * Returns whether this owner has already been disposed.
     */
    public boolean isDisposed() {
        return disposed;
    }

    /**
     * Disposes all child owners and runs all registered cleanup callbacks (in reverse registration order).
     */
    public void dispose() {
        if (disposed) {
            return;
        }
        disposed = true;
        if (parent != null && !parent.disposed) {
            parent.children.remove(this);
        }
        disposeChildrenAndCleanups();
        context = null;
        errorHandler = null;
    }

    /**
     * Runnable disposal handle alias for {@link #dispose()}.
     */
    @Override
    public void run() {
        dispose();
    }

    /**
     * MountHandle disposal alias for {@link #dispose()}.
     */
    @Override
    public void unmount() {
        dispose();
    }

    /**
     * Package-private helper for Effect: disposes everything registered during the previous run
     * without permanently marking this owner disposed.
     */
    void clearChildrenAndCleanups() {
        disposeChildrenAndCleanups();
        context = null;
    }

    private void disposeChildrenAndCleanups() {
        if (!children.isEmpty()) {
            List<Owner> childSnapshot = new ArrayList<>(children);
            children.clear();
            for (int i = childSnapshot.size() - 1; i >= 0; i--) {
                childSnapshot.get(i).dispose();
            }
        }
        if (!cleanups.isEmpty()) {
            List<Runnable> cleanupSnapshot = new ArrayList<>(cleanups);
            cleanups.clear();
            for (int i = cleanupSnapshot.size() - 1; i >= 0; i--) {
                cleanupSnapshot.get(i).run();
            }
        }
    }
}
