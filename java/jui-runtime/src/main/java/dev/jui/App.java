package dev.jui;

import dev.jui.component.Component;
import dev.jui.dom.Dom;
import dev.jui.dom.EventRegistry;
import dev.jui.ffi.NativeHost;
import dev.jui.signal.Owner;
import dev.jui.signal.Signal;
import java.util.Objects;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.Consumer;
import java.util.function.Supplier;

/**
 * Application lifecycle entry point connecting JUI's Java runtime to the native GPUI host.
 */
public final class App {
    private static final ConcurrentHashMap<Integer, Runnable> DISPATCH_TASKS = new ConcurrentHashMap<>();
    private static final AtomicInteger NEXT_TASK_ID = new AtomicInteger(1);

    private static volatile Owner rootOwner;
    private static volatile Consumer<Runnable> dispatcherOverride;

    private App() {}

    /**
     * Launches the GPUI window on the calling thread, mounts the root component when ready,
     * and blocks until the application exits.
     */
    public static void run(String title, int width, int height, Supplier<Component> rootFactory) {
        Objects.requireNonNull(rootFactory, "rootFactory");
        Signal.bindUiThread();
        Dom.setCommandSink(NativeHost::flushCommands);

        try {
            NativeHost.appRun(
                    title,
                    width,
                    height,
                    () -> {
                        rootOwner = Dom.mountTracked(Dom.root(), null, (parent, anchor) -> {
                            Component root = rootFactory.get();
                            if (root != null) {
                                root.mount(parent, anchor);
                            }
                        });
                        Dom.flush();
                    },
                    EventRegistry::dispatch,
                    taskId -> {
                        Runnable task = DISPATCH_TASKS.remove(taskId);
                        if (task != null) {
                            Signal.batch(task);
                            Dom.flush();
                        }
                    }
            );
        } finally {
            Owner owner = rootOwner;
            rootOwner = null;
            if (owner != null) {
                owner.dispose();
            }
            DISPATCH_TASKS.clear();
            Signal.unbindUiThread();
        }
    }

    /**
     * Thread-safe: schedules {@code task} to execute on the GPUI main UI thread inside a reactive batch.
     */
    public static void dispatch(Runnable task) {
        Objects.requireNonNull(task, "task");
        Consumer<Runnable> override = dispatcherOverride;
        if (override != null) {
            override.accept(task);
            return;
        }
        int taskId = NEXT_TASK_ID.getAndIncrement();
        DISPATCH_TASKS.put(taskId, task);
        try {
            NativeHost.dispatchMain(taskId);
        } catch (LinkageError | IllegalArgumentException noNativeHost) {
            // Headless/unit contexts without a native library execute the task inline as if the
            // GPUI main thread had drained it.
            DISPATCH_TASKS.remove(taskId);
            Signal.batch(task);
            Dom.flush();
        }
    }

    /**
     * Test/custom-host hook: routes {@link #dispatch(Runnable)} calls to {@code dispatcher} instead
     * of the native GPUI main-thread queue. Pass {@code null} to restore native dispatch.
     */
    public static void setDispatcher(Consumer<Runnable> dispatcher) {
        dispatcherOverride = dispatcher;
    }

    /**
     * Restores native {@link #dispatch(Runnable)} behavior.
     */
    public static void clearDispatcher() {
        dispatcherOverride = null;
    }

    /**
     * Requests graceful shutdown of the native GPUI application.
     */
    public static void quit() {
        NativeHost.quit();
    }
}
