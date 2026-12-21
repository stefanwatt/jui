package dev.jui.signal;

import java.util.Comparator;
import java.util.PriorityQueue;

/**
 * Package-private scheduler and tracking context for JUI's fine-grained reactive graph.
 */
final class ReactiveRuntime {
    private static final int MAX_FLUSH_ITERATIONS = 10_000;

    private static ReactiveObserver currentObserver;
    private static Owner currentOwner;
    private static int batchDepth;
    private static boolean flushing;
    private static long nextEffectId = 1;

    private static final PriorityQueue<Effect> pendingEffects =
            new PriorityQueue<>(Comparator.comparingLong(Effect::id));

    private static volatile Runnable postFlushHook;

    private ReactiveRuntime() {}

    static ReactiveObserver currentObserver() {
        return currentObserver;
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
            pendingEffects.add(effect);
        }
    }

    static void beginBatch() {
        batchDepth++;
    }

    static void endBatch() {
        if (batchDepth > 0) {
            batchDepth--;
        }
        if (batchDepth == 0) {
            flushIfNeeded();
        }
    }

    static void flushIfNeeded() {
        if (batchDepth > 0 || flushing) {
            return;
        }
        if (pendingEffects.isEmpty()) {
            return;
        }
        flushing = true;
        boolean ranAny = false;
        try {
            int iterations = 0;
            while (!pendingEffects.isEmpty()) {
                if (++iterations > MAX_FLUSH_ITERATIONS) {
                    pendingEffects.clear();
                    throw new IllegalStateException(
                            "Infinite reactive loop detected (exceeded " + MAX_FLUSH_ITERATIONS + " effect runs)");
                }
                Effect effect = pendingEffects.poll();
                if (effect == null || effect.isDisposed()) {
                    continue;
                }
                if (effect.flush()) {
                    ranAny = true;
                }
            }
        } finally {
            flushing = false;
        }
        if (ranAny) {
            Runnable hook = postFlushHook;
            if (hook != null) {
                hook.run();
            }
        }
    }

    static void resetForTesting() {
        currentObserver = null;
        currentOwner = null;
        batchDepth = 0;
        flushing = false;
        nextEffectId = 1;
        pendingEffects.clear();
    }
}
