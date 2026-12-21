package dev.jui.dom;

import dev.jui.signal.Signal;
import java.util.HashMap;
import java.util.Map;
import java.util.Objects;
import java.util.function.Consumer;

/**
 * Registry mapping native {@code u32} callback IDs to Java DOM event handlers.
 * Dispatches incoming events inside a {@link Signal#batch(Runnable)} followed by {@link Dom#flush()}.
 */
public final class EventRegistry {
    public static final byte EVENT_CLICK = 1;
    public static final byte EVENT_INPUT = 2;
    public static final byte EVENT_KEYDOWN = 3;
    public static final byte EVENT_FOCUS = 4;
    public static final byte EVENT_BLUR = 5;
    public static final byte EVENT_KEYUP = 6;
    public static final byte EVENT_CHANGE = 7;
    public static final byte EVENT_MOUSEENTER = 8;
    public static final byte EVENT_MOUSELEAVE = 9;
    public static final byte EVENT_MOUSEDOWN = 10;
    public static final byte EVENT_MOUSEUP = 11;

    private static int nextCallbackId = 1;
    private static final Map<Integer, Runnable> clickHandlers = new HashMap<>();
    private static final Map<Integer, Consumer<InputEvent>> inputHandlers = new HashMap<>();
    private static final Map<Integer, Consumer<KeyEvent>> keyDownHandlers = new HashMap<>();
    private static final Map<Integer, Runnable> focusHandlers = new HashMap<>();
    private static final Map<Integer, Runnable> blurHandlers = new HashMap<>();
    private static final Map<Integer, Consumer<KeyEvent>> keyUpHandlers = new HashMap<>();
    private static final Map<Integer, Consumer<InputEvent>> changeHandlers = new HashMap<>();
    private static final Map<Integer, Runnable> mouseHandlers = new HashMap<>();

    private EventRegistry() {}

    public static int registerClick(Runnable handler) {
        Signal.checkUiThread();
        Objects.requireNonNull(handler, "handler");
        int id = nextCallbackId++;
        clickHandlers.put(id, handler);
        return id;
    }

    public static int registerInput(Consumer<InputEvent> handler) {
        Signal.checkUiThread();
        Objects.requireNonNull(handler, "handler");
        int id = nextCallbackId++;
        inputHandlers.put(id, handler);
        return id;
    }

    public static int registerKeyDown(Consumer<KeyEvent> handler) {
        Signal.checkUiThread();
        Objects.requireNonNull(handler, "handler");
        int id = nextCallbackId++;
        keyDownHandlers.put(id, handler);
        return id;
    }

    public static int registerFocus(Runnable handler) {
        Signal.checkUiThread();
        Objects.requireNonNull(handler, "handler");
        int id = nextCallbackId++;
        focusHandlers.put(id, handler);
        return id;
    }

    public static int registerBlur(Runnable handler) {
        Signal.checkUiThread();
        Objects.requireNonNull(handler, "handler");
        int id = nextCallbackId++;
        blurHandlers.put(id, handler);
        return id;
    }

    public static int registerKeyUp(Consumer<KeyEvent> handler) {
        Signal.checkUiThread();
        Objects.requireNonNull(handler, "handler");
        int id = nextCallbackId++;
        keyUpHandlers.put(id, handler);
        return id;
    }

    public static int registerChange(Consumer<InputEvent> handler) {
        Signal.checkUiThread();
        Objects.requireNonNull(handler, "handler");
        int id = nextCallbackId++;
        changeHandlers.put(id, handler);
        return id;
    }

    public static int registerMouseEnter(Runnable handler) {
        return registerMouse(handler);
    }

    public static int registerMouseLeave(Runnable handler) {
        return registerMouse(handler);
    }

    public static int registerMouseDown(Runnable handler) {
        return registerMouse(handler);
    }

    public static int registerMouseUp(Runnable handler) {
        return registerMouse(handler);
    }

    private static int registerMouse(Runnable handler) {
        Signal.checkUiThread();
        Objects.requireNonNull(handler, "handler");
        int id = nextCallbackId++;
        mouseHandlers.put(id, handler);
        return id;
    }

    public static void unregister(int callbackId) {
        Signal.checkUiThread();
        if (callbackId == 0) {
            return;
        }
        clickHandlers.remove(callbackId);
        inputHandlers.remove(callbackId);
        keyDownHandlers.remove(callbackId);
        focusHandlers.remove(callbackId);
        blurHandlers.remove(callbackId);
        keyUpHandlers.remove(callbackId);
        changeHandlers.remove(callbackId);
        mouseHandlers.remove(callbackId);
    }

    /**
     * Dispatches a native event callback inside an untracked reactive batch and flushes any resulting DOM mutations.
     */
    public static void dispatch(int callbackId, byte eventType, String payload) {
        Signal.checkUiThread();
        Signal.batch(() -> Signal.<Void>untracked(() -> {
            switch (eventType) {
                case EVENT_CLICK -> {
                    Runnable handler = clickHandlers.get(callbackId);
                    if (handler != null) {
                        handler.run();
                    }
                }
                case EVENT_INPUT -> {
                    Consumer<InputEvent> handler = inputHandlers.get(callbackId);
                    if (handler != null) {
                        handler.accept(new InputEvent(payload == null ? "" : payload));
                    }
                }
                case EVENT_KEYDOWN -> {
                    Consumer<KeyEvent> handler = keyDownHandlers.get(callbackId);
                    if (handler != null) {
                        handler.accept(KeyEvent.fromPayload(payload));
                    }
                }
                case EVENT_FOCUS -> {
                    Runnable handler = focusHandlers.get(callbackId);
                    if (handler != null) {
                        handler.run();
                    }
                }
                case EVENT_BLUR -> {
                    Runnable handler = blurHandlers.get(callbackId);
                    if (handler != null) {
                        handler.run();
                    }
                }
                case EVENT_KEYUP -> {
                    Consumer<KeyEvent> handler = keyUpHandlers.get(callbackId);
                    if (handler != null) {
                        handler.accept(KeyEvent.fromPayload(payload));
                    }
                }
                case EVENT_CHANGE -> {
                    Consumer<InputEvent> handler = changeHandlers.get(callbackId);
                    if (handler != null) {
                        handler.accept(new InputEvent(payload == null ? "" : payload));
                    }
                }
                case EVENT_MOUSEENTER, EVENT_MOUSELEAVE, EVENT_MOUSEDOWN, EVENT_MOUSEUP -> {
                    Runnable handler = mouseHandlers.get(callbackId);
                    if (handler != null) {
                        handler.run();
                    }
                }
                default -> {
                    // Ignore unknown event types
                }
            }
            return null;
        }));
        Dom.flush();
    }

    /**
     * Returns the total number of currently registered event handlers (useful for leak verification in tests).
     */
    public static int registeredCount() {
        return clickHandlers.size()
                + inputHandlers.size()
                + keyDownHandlers.size()
                + focusHandlers.size()
                + blurHandlers.size()
                + keyUpHandlers.size()
                + changeHandlers.size()
                + mouseHandlers.size();
    }

    static void reset() {
        nextCallbackId = 1;
        clickHandlers.clear();
        inputHandlers.clear();
        keyDownHandlers.clear();
        focusHandlers.clear();
        blurHandlers.clear();
        keyUpHandlers.clear();
        changeHandlers.clear();
        mouseHandlers.clear();
    }
}
