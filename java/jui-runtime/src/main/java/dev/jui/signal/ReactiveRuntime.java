package dev.jui.signal;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.PriorityQueue;

/**
 * Package-private scheduler and tracking context for JUI's fine-grained reactive graph.
 */
public final class ReactiveRuntime {
    private static final int MAX_FLUSH_ITERATIONS = 10_000;

    private static ReactiveObserver currentObserver;
    private static Owner currentOwner;
    private static int batchDepth;
    private static boolean flushing;
    private static long nextEffectId = 1;

    private static final PriorityQueue<Effect> pendingRenderEffects =
            new PriorityQueue<>(Comparator.comparingLong(Effect::id));
    private static final PriorityQueue<Effect> pendingUserEffects =
            new PriorityQueue<>(Comparator.comparingLong(Effect::id));
    private static final List<Runnable> deferredFlushActions = new ArrayList<>();
    private static boolean drainingDeferredActions;

    private static volatile Runnable postFlushHook;
    private static volatile Thread uiThread;

    private ReactiveRuntime() {}

    static ReactiveObserver currentObserver() {
        return currentObserver;
    }

    static boolean isTracking() {
        return currentObserver != null;
    }

    static ReactiveObserver swapObserver(ReactiveObserver next) {
        ReactiveObserver prev = currentObserver;
        currentObserver = next;
        return prev;
    }

    static Owner currentOwner() {
        return currentOwner;
    }

    static Owner swapOwner(Owner next) {
        Owner prev = currentOwner;
        currentOwner = next;
        return prev;
    }

    static long nextEffectId() {
        return nextEffectId++;
    }

    static void track(ReactiveSource source) {
        ReactiveObserver obs = currentObserver;
        if (obs != null) {
            obs.track(source);
        }
    }

    static void setPostFlushHook(Runnable hook) {
        postFlushHook = hook;
    }

    static void scheduleEffect(Effect effect) {
        if (effect.isDisposed()) {
            return;
        }
        if (effect.markPending()) {
            if (effect.phase() == EffectPhase.RENDER) {
                pendingRenderEffects.add(effect);
            } else {
                pendingUserEffects.add(effect);
            }
        }
    }

    static void enqueueDeferredEffect(Effect effect) {
        scheduleEffect(effect);
    }

    static void beginBatch() {
        batchDepth++;
    }

    static void endBatch() {
        if (batchDepth > 0) {
            batchDepth--;
        }
        if (batchDepth == 0) {
            try {
                flushIfNeeded();
            } finally {
                drainDeferredFlushActions();
            }
        }
    }

    /**
     * Runs {@code action} at the end of the current reactive flush/batch, or immediately when no
     * batch/flush is active. Used to defer external subscription teardown across transient
     * re-tracks.
     */
    static void deferUntilEndOfFlush(Runnable action) {
        if (batchDepth == 0 && !flushing) {
            action.run();
        } else {
            deferredFlushActions.add(action);
        }
    }

    private static void drainDeferredFlushActions() {
        if (drainingDeferredActions || batchDepth > 0 || flushing) {
            return;
        }
        drainingDeferredActions = true;
        Throwable firstError = null;
        try {
            while (!deferredFlushActions.isEmpty()) {
                List<Runnable> snapshot = new ArrayList<>(deferredFlushActions);
                deferredFlushActions.clear();
                for (Runnable action : snapshot) {
                    try {
                        action.run();
                    } catch (Throwable t) {
                        if (firstError == null) {
                            firstError = t;
                        }
                    }
                }
            }
        } finally {
            drainingDeferredActions = false;
        }
        if (firstError != null) {
            if (firstError instanceof RuntimeException runtime) {
                throw runtime;
            }
            if (firstError instanceof Error err) {
                throw err;
            }
            throw new RuntimeException(firstError);
        }
    }

    static void flushIfNeeded() {
        if (batchDepth > 0 || flushing) {
            return;
        }
        if (pendingRenderEffects.isEmpty() && pendingUserEffects.isEmpty()) {
            return;
        }
        flushing = true;
        boolean ranAny = false;
        boolean needDomCommit = true;
        try {
            int iterations = 0;
            while (!pendingRenderEffects.isEmpty() || !pendingUserEffects.isEmpty()) {
                if (++iterations > MAX_FLUSH_ITERATIONS) {
                    pendingRenderEffects.clear();
                    pendingUserEffects.clear();
                    throw new IllegalStateException(
                            "Infinite reactive loop detected (exceeded " + MAX_FLUSH_ITERATIONS + " effect runs)");
                }
                // Render-phase effects always drain before any user effect runs.
                if (!pendingRenderEffects.isEmpty()) {
                    Effect effect = pendingRenderEffects.poll();
                    if (effect == null || effect.isDisposed()) {
                        continue;
                    }
                    if (effect.flush()) {
                        ranAny = true;
                        needDomCommit = true;
                    }
                    continue;
                }

                // Commit pending DOM commands (from render effects or prior DOM mutations)
                // before user effects run, so user effects can observe updated DOM state.
                if (needDomCommit) {
                    runPostFlushHook();
                    needDomCommit = false;
                }

                Effect effect = pendingUserEffects.poll();
                if (effect == null || effect.isDisposed()) {
                    continue;
                }
                if (effect.flush()) {
                    ranAny = true;
                }
            }
        } finally {
            flushing = false;
            if (batchDepth == 0) {
                drainDeferredFlushActions();
            }
        }
        if (ranAny) {
            // Flush DOM commands produced by user effects (no-op if nothing was queued).
            runPostFlushHook();
        }
    }

    /**
     * Forces any pending effects and DOM commands to flush immediately, even inside an active batch.
     */
    static void flushSync() {
        if (flushing) {
            return;
        }
        int savedDepth = batchDepth;
        batchDepth = 0;
        try {
            flushIfNeeded();
        } finally {
            batchDepth = savedDepth;
        }
        runPostFlushHook();
        if (batchDepth == 0) {
            drainDeferredFlushActions();
        }
    }

    private static void runPostFlushHook() {
        Runnable hook = postFlushHook;
        if (hook != null) {
            hook.run();
        }
    }

    /**
     * Binds UI-thread confinement to the current thread (called by {@code App.run} on the GPUI UI thread).
     */
    public static void bindUiThread() {
        uiThread = Thread.currentThread();
    }

    /**
     * Binds UI-thread confinement to a specific thread (useful for tests and custom hosts).
     */
    public static void bindUiThread(Thread thread) {
        uiThread = thread;
    }

    /**
     * Clears UI-thread confinement.
     */
    public static void unbindUiThread() {
        uiThread = null;
    }

    /**
     * Throws {@link IllegalStateException} if a UI thread has been bound and the current thread is not it.
     */
    public static void checkUiThread() {
        Thread bound = uiThread;
        if (bound != null && Thread.currentThread() != bound) {
            throw new IllegalStateException(
                    "JUI reactive signal and DOM mutations must run on the UI thread; "
                            + "use App.dispatch(...) to schedule work from background threads");
        }
    }

    /**
     * Returns {@code true} when called on the bound UI thread, or when no UI thread has been bound.
     */
    public static boolean isUiThread() {
        Thread bound = uiThread;
        return bound == null || Thread.currentThread() == bound;
    }

    static void resetForTesting() {
        currentObserver = null;
        currentOwner = null;
        batchDepth = 0;
        flushing = false;
        nextEffectId = 1;
        pendingRenderEffects.clear();
        pendingUserEffects.clear();
        deferredFlushActions.clear();
        drainingDeferredActions = false;
        uiThread = null;
    }
}
