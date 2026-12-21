package dev.jui.ffi;

import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.foreign.ValueLayout;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Objects;
import java.util.function.IntConsumer;

/**
 * Java 25 Foreign Function & Memory (FFM) bridge to the native GPUI host library ({@code libjui_gpui.so}).
 * <p>
 * Lazily loads the native library on first invocation so unit tests can run with a mock {@link CommandSink}
 * without requiring the native shared library to be present.
 */
@SuppressWarnings("restricted")
public final class NativeHost {
    /**
     * Callback invoked on the GPUI main UI thread when a DOM event fires.
     */
    @FunctionalInterface
    public interface EventCallback {
        void onEvent(int callbackId, byte eventType, String payload);
    }

    private static final String PROP_NATIVE_LIB = "jui.native.lib";
    private static final String ENV_NATIVE_LIB = "JUI_NATIVE_LIB";

    private static final FunctionDescriptor ON_READY_DESC = FunctionDescriptor.ofVoid();
    private static final FunctionDescriptor ON_EVENT_DESC = FunctionDescriptor.ofVoid(
            ValueLayout.JAVA_INT,
            ValueLayout.JAVA_BYTE,
            ValueLayout.ADDRESS,
            ValueLayout.JAVA_INT
    );
    private static final FunctionDescriptor ON_DISPATCH_DESC = FunctionDescriptor.ofVoid(
            ValueLayout.JAVA_INT
    );

    private static final FunctionDescriptor JUI_APP_RUN_DESC = FunctionDescriptor.ofVoid(
            ValueLayout.ADDRESS,  // title_ptr
            ValueLayout.JAVA_INT, // title_len
            ValueLayout.JAVA_INT, // width
            ValueLayout.JAVA_INT, // height
            ValueLayout.ADDRESS,  // on_ready
            ValueLayout.ADDRESS,  // on_event
            ValueLayout.ADDRESS   // on_dispatch
    );
    private static final FunctionDescriptor JUI_FLUSH_COMMANDS_DESC = FunctionDescriptor.ofVoid(
            ValueLayout.ADDRESS,  // buf_ptr
            ValueLayout.JAVA_INT  // buf_len
    );
    private static final FunctionDescriptor JUI_DISPATCH_MAIN_DESC = FunctionDescriptor.ofVoid(
            ValueLayout.JAVA_INT  // task_id
    );
    private static final FunctionDescriptor JUI_QUIT_DESC = FunctionDescriptor.ofVoid();

    /**
     * Global arena keeping the loaded native library and FFM upcall stubs pinned for the JVM lifetime
     * so GC can never collect function pointers held by Rust/GPUI.
     */
    private static final Arena GLOBAL_ARENA = Arena.global();

    private static volatile boolean initialized;
    private static MethodHandle juiAppRun;
    private static MethodHandle juiFlushCommands;
    private static MethodHandle juiDispatchMain;
    private static MethodHandle juiQuit;

    // Pinned upcall stubs (strongly referenced + allocated in Arena.global())
    private static MemorySegment onReadyStub;
    private static MemorySegment onEventStub;
    private static MemorySegment onDispatchStub;

    // Active Java callback targets invoked by the static upcall trampolines
    private static volatile Runnable onReadyHandler;
    private static volatile EventCallback onEventHandler;
    private static volatile IntConsumer onDispatchHandler;

    private NativeHost() {}

    /**
     * Starts GPUI on the calling thread and blocks until the application exits.
     */
    public static void appRun(
            String title,
            int width,
            int height,
            Runnable onReady,
            EventCallback onEvent,
            IntConsumer onDispatch
    ) {
        Objects.requireNonNull(onReady, "onReady");
        Objects.requireNonNull(onEvent, "onEvent");
        Objects.requireNonNull(onDispatch, "onDispatch");

        ensureInitialized();
        onReadyHandler = onReady;
        onEventHandler = onEvent;
        onDispatchHandler = onDispatch;

        byte[] titleBytes = (title == null ? "" : title).getBytes(StandardCharsets.UTF_8);
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment titleSeg = allocateBytes(arena, titleBytes, titleBytes.length);
            juiAppRun.invokeExact(
                    titleSeg,
                    titleBytes.length,
                    width,
                    height,
                    onReadyStub,
                    onEventStub,
                    onDispatchStub
            );
        } catch (Throwable t) {
            throw propagate(t);
        }
    }

    /**
     * Flushes a little-endian binary command buffer to the native GPUI host.
     */
    public static void flushCommands(byte[] bytes, int length) {
        if (bytes == null || length <= 0) {
            return;
        }
        if (length > bytes.length) {
            throw new IllegalArgumentException("length (" + length + ") exceeds bytes.length (" + bytes.length + ")");
        }
        ensureInitialized();
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment seg = allocateBytes(arena, bytes, length);
            juiFlushCommands.invokeExact(seg, length);
        } catch (Throwable t) {
            throw propagate(t);
        }
    }

    /**
     * Thread-safe: schedules {@code on_dispatch(taskId)} to execute on the GPUI main UI thread.
     */
    public static void dispatchMain(int taskId) {
        ensureInitialized();
        try {
            juiDispatchMain.invokeExact(taskId);
        } catch (Throwable t) {
            throw propagate(t);
        }
    }

    /**
     * Requests graceful shutdown of the GPUI application.
     */
    public static void quit() {
        ensureInitialized();
        try {
            juiQuit.invokeExact();
        } catch (Throwable t) {
            throw propagate(t);
        }
    }

    private static synchronized void ensureInitialized() {
        if (initialized) {
            return;
        }
        Linker linker = Linker.nativeLinker();
        SymbolLookup lookup = loadNativeLibrary();

        juiAppRun = downcall(linker, lookup, "jui_app_run", JUI_APP_RUN_DESC);
        juiFlushCommands = downcall(linker, lookup, "jui_flush_commands", JUI_FLUSH_COMMANDS_DESC);
        juiDispatchMain = downcall(linker, lookup, "jui_dispatch_main", JUI_DISPATCH_MAIN_DESC);
        juiQuit = downcall(linker, lookup, "jui_quit", JUI_QUIT_DESC);

        try {
            MethodHandles.Lookup mhLookup = MethodHandles.lookup();
            MethodHandle readyTarget = mhLookup.findStatic(
                    NativeHost.class,
                    "upcallOnReady",
                    MethodType.methodType(void.class)
            );
            MethodHandle eventTarget = mhLookup.findStatic(
                    NativeHost.class,
                    "upcallOnEvent",
                    MethodType.methodType(void.class, int.class, byte.class, MemorySegment.class, int.class)
            );
            MethodHandle dispatchTarget = mhLookup.findStatic(
                    NativeHost.class,
                    "upcallOnDispatch",
                    MethodType.methodType(void.class, int.class)
            );

            onReadyStub = linker.upcallStub(readyTarget, ON_READY_DESC, GLOBAL_ARENA);
            onEventStub = linker.upcallStub(eventTarget, ON_EVENT_DESC, GLOBAL_ARENA);
            onDispatchStub = linker.upcallStub(dispatchTarget, ON_DISPATCH_DESC, GLOBAL_ARENA);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException("Failed to create FFM upcall stubs", e);
        }

        initialized = true;
    }

    private static MethodHandle downcall(
            Linker linker,
            SymbolLookup lookup,
            String symbolName,
            FunctionDescriptor descriptor
    ) {
        MemorySegment symbol = lookup.find(symbolName)
                .orElseThrow(() -> new UnsatisfiedLinkError("Native symbol not found: " + symbolName));
        return linker.downcallHandle(symbol, descriptor);
    }

    private static SymbolLookup loadNativeLibrary() {
        String prop = System.getProperty(PROP_NATIVE_LIB);
        if (prop != null && !prop.isBlank()) {
            return loadFromSpec(prop.trim());
        }
        String env = System.getenv(ENV_NATIVE_LIB);
        if (env != null && !env.isBlank()) {
            return loadFromSpec(env.trim());
        }
        String mapped = System.mapLibraryName("jui_gpui");
        try {
            return SymbolLookup.libraryLookup(mapped, GLOBAL_ARENA);
        } catch (IllegalArgumentException e) {
            // Also try literal Linux fallback name if running on Linux or relative path
            if (!"libjui_gpui.so".equals(mapped)) {
                return SymbolLookup.libraryLookup("libjui_gpui.so", GLOBAL_ARENA);
            }
            throw e;
        }
    }

    private static SymbolLookup loadFromSpec(String spec) {
        Path path = Path.of(spec);
        if (path.isAbsolute() || spec.contains("/") || spec.contains("\\") || Files.exists(path)) {
            return SymbolLookup.libraryLookup(path.toAbsolutePath().normalize(), GLOBAL_ARENA);
        }
        return SymbolLookup.libraryLookup(spec, GLOBAL_ARENA);
    }

    private static MemorySegment allocateBytes(Arena arena, byte[] src, int length) {
        if (length == 0) {
            return arena.allocate(1);
        }
        MemorySegment seg = arena.allocate(length);
        MemorySegment.copy(src, 0, seg, ValueLayout.JAVA_BYTE, 0, length);
        return seg;
    }

    // ---- FFM Upcall Trampolines (never let exceptions unwind into native code) ----

    @SuppressWarnings("unused")
    private static void upcallOnReady() {
        try {
            Runnable handler = onReadyHandler;
            if (handler != null) {
                handler.run();
            }
        } catch (Throwable t) {
            System.err.println("[JUI] Uncaught exception in on_ready callback:");
            t.printStackTrace(System.err);
        }
    }

    @SuppressWarnings("unused")
    private static void upcallOnEvent(int callbackId, byte eventType, MemorySegment payloadPtr, int payloadLen) {
        try {
            EventCallback handler = onEventHandler;
            if (handler == null) {
                return;
            }
            String payload;
            if (payloadLen <= 0 || payloadPtr == null || payloadPtr.equals(MemorySegment.NULL)) {
                payload = "";
            } else {
                byte[] bytes = payloadPtr
                        .reinterpret(Integer.toUnsignedLong(payloadLen))
                        .toArray(ValueLayout.JAVA_BYTE);
                payload = new String(bytes, StandardCharsets.UTF_8);
            }
            handler.onEvent(callbackId, eventType, payload);
        } catch (Throwable t) {
            System.err.println("[JUI] Uncaught exception in on_event callback:");
            t.printStackTrace(System.err);
        }
    }

    @SuppressWarnings("unused")
    private static void upcallOnDispatch(int taskId) {
        try {
            IntConsumer handler = onDispatchHandler;
            if (handler != null) {
                handler.accept(taskId);
            }
        } catch (Throwable t) {
            System.err.println("[JUI] Uncaught exception in on_dispatch callback:");
            t.printStackTrace(System.err);
        }
    }

    private static RuntimeException propagate(Throwable t) {
        if (t instanceof RuntimeException re) {
            return re;
        }
        if (t instanceof Error err) {
            throw err;
        }
        return new RuntimeException("Native FFM invocation failed", t);
    }
}
