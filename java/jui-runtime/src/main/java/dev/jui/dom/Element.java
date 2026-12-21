package dev.jui.dom;

import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import java.util.function.Consumer;

/**
 * Retained DOM element node supporting classes, attributes, events, and child manipulation.
 */
public final class Element extends Node {
    Node firstChild;
    Node lastChild;

    private final String tag;
    private String lastClass;
    private boolean hasLastClass;
    private final Map<String, String> lastAttrs = new HashMap<>();

    private int clickCallbackId;
    private int inputCallbackId;
    private int keyDownCallbackId;
    private int focusCallbackId;
    private int blurCallbackId;
    private int keyUpCallbackId;
    private int changeCallbackId;
    private int mouseEnterCallbackId;
    private int mouseLeaveCallbackId;
    private int mouseDownCallbackId;
    private int mouseUpCallbackId;

    Element(int id) {
        this(id, "");
    }

    Element(int id, String tag) {
        super(id);
        this.tag = tag == null ? "" : tag.toLowerCase(Locale.ROOT);
    }

    public Element setClass(String className) {
        if (hasLastClass && Objects.equals(lastClass, className)) {
            return this;
        }
        lastClass = className;
        hasLastClass = true;
        Dom.emitSetClass(id(), className);
        return this;
    }

    public Element setAttr(String key, String value) {
        Objects.requireNonNull(key, "key");
        if (value == null) {
            return removeAttr(key);
        }
        String cacheKey = normalizeAttrKey(key);
        if (!alwaysEmitAttr(cacheKey)
                && lastAttrs.containsKey(cacheKey)
                && Objects.equals(lastAttrs.get(cacheKey), value)) {
            return this;
        }
        lastAttrs.put(cacheKey, value);
        Dom.emitSetAttr(id(), key, value);
        return this;
    }

    public Element removeAttr(String key) {
        Objects.requireNonNull(key, "key");
        String cacheKey = normalizeAttrKey(key);
        if (!lastAttrs.containsKey(cacheKey)) {
            return this;
        }
        lastAttrs.remove(cacheKey);
        Dom.emitRemoveAttr(id(), key);
        return this;
    }

    /**
     * Updates the Java-side attribute cache to reflect a mutation performed natively
     * (for example, typing into a controlled {@code <input>} / {@code <textarea>}).
     * Emits no FFI command because the native side already holds {@code value}.
     */
    public void syncAttrFromNative(String key, String value) {
        Objects.requireNonNull(key, "key");
        String cacheKey = normalizeAttrKey(key);
        if (value == null) {
            lastAttrs.remove(cacheKey);
        } else {
            lastAttrs.put(cacheKey, value);
        }
    }

    private boolean alwaysEmitAttr(String cacheKey) {
        // Native interactions mutate `<input>`/`<textarea>`/`<select>` value and checkbox
        // `checked` directly on the Rust side, so always emit controlled updates rather than
        // relying on a cache that may no longer match the native attribute.
        if ("value".equals(cacheKey)
                && ("input".equals(tag) || "textarea".equals(tag) || "select".equals(tag))) {
            return true;
        }
        return "checked".equals(cacheKey) && ("input".equals(tag) || "checkbox".equals(tag));
    }

    private static String normalizeAttrKey(String key) {
        return key.toLowerCase(Locale.ROOT);
    }

    private boolean isDisabledAttr() {
        String val = lastAttrs.get("disabled");
        return val != null && !"false".equalsIgnoreCase(val);
    }

    public Element onClick(Runnable handler) {
        if (clickCallbackId != 0) {
            EventRegistry.unregister(clickCallbackId);
            clickCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_CLICK);
        } else {
            clickCallbackId = EventRegistry.registerClick(() -> {
                if (!isDisabledAttr()) {
                    handler.run();
                }
            });
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_CLICK, clickCallbackId);
        }
        return this;
    }

    public Element onInput(Consumer<InputEvent> handler) {
        if (inputCallbackId != 0) {
            EventRegistry.unregister(inputCallbackId);
            inputCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_INPUT);
        } else {
            inputCallbackId = EventRegistry.registerInput(e -> {
                if (!isDisabledAttr()) {
                    handler.accept(e);
                }
            });
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_INPUT, inputCallbackId);
        }
        return this;
    }

    public Element onKeyDown(Consumer<KeyEvent> handler) {
        if (keyDownCallbackId != 0) {
            EventRegistry.unregister(keyDownCallbackId);
            keyDownCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_KEYDOWN);
        } else {
            keyDownCallbackId = EventRegistry.registerKeyDown(e -> {
                if (!isDisabledAttr()) {
                    handler.accept(e);
                }
            });
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_KEYDOWN, keyDownCallbackId);
        }
        return this;
    }

    public Element onKeyUp(Consumer<KeyEvent> handler) {
        if (keyUpCallbackId != 0) {
            EventRegistry.unregister(keyUpCallbackId);
            keyUpCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_KEYUP);
        } else {
            keyUpCallbackId = EventRegistry.registerKeyUp(e -> {
                if (!isDisabledAttr()) {
                    handler.accept(e);
                }
            });
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_KEYUP, keyUpCallbackId);
        }
        return this;
    }

    public Element onFocus(Runnable handler) {
        if (focusCallbackId != 0) {
            EventRegistry.unregister(focusCallbackId);
            focusCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_FOCUS);
        } else {
            focusCallbackId = EventRegistry.registerFocus(() -> {
                if (!isDisabledAttr()) {
                    handler.run();
                }
            });
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_FOCUS, focusCallbackId);
        }
        return this;
    }

    public Element onBlur(Runnable handler) {
        if (blurCallbackId != 0) {
            EventRegistry.unregister(blurCallbackId);
            blurCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_BLUR);
        } else {
            blurCallbackId = EventRegistry.registerBlur(() -> {
                if (!isDisabledAttr()) {
                    handler.run();
                }
            });
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_BLUR, blurCallbackId);
        }
        return this;
    }

    public Element onChange(Consumer<InputEvent> handler) {
        if (changeCallbackId != 0) {
            EventRegistry.unregister(changeCallbackId);
            changeCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_CHANGE);
        } else {
            changeCallbackId = EventRegistry.registerChange(e -> {
                if (!isDisabledAttr()) {
                    handler.accept(e);
                }
            });
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_CHANGE, changeCallbackId);
        }
        return this;
    }

    public Element onMouseEnter(Runnable handler) {
        if (mouseEnterCallbackId != 0) {
            EventRegistry.unregister(mouseEnterCallbackId);
            mouseEnterCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_MOUSEENTER);
        } else {
            mouseEnterCallbackId = EventRegistry.registerMouseEnter(handler);
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_MOUSEENTER, mouseEnterCallbackId);
        }
        return this;
    }

    public Element onMouseLeave(Runnable handler) {
        if (mouseLeaveCallbackId != 0) {
            EventRegistry.unregister(mouseLeaveCallbackId);
            mouseLeaveCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_MOUSELEAVE);
        } else {
            mouseLeaveCallbackId = EventRegistry.registerMouseLeave(handler);
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_MOUSELEAVE, mouseLeaveCallbackId);
        }
        return this;
    }

    public Element onMouseDown(Runnable handler) {
        if (mouseDownCallbackId != 0) {
            EventRegistry.unregister(mouseDownCallbackId);
            mouseDownCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_MOUSEDOWN);
        } else {
            mouseDownCallbackId = EventRegistry.registerMouseDown(() -> {
                if (!isDisabledAttr()) {
                    handler.run();
                }
            });
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_MOUSEDOWN, mouseDownCallbackId);
        }
        return this;
    }

    public Element onMouseUp(Runnable handler) {
        if (mouseUpCallbackId != 0) {
            EventRegistry.unregister(mouseUpCallbackId);
            mouseUpCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_MOUSEUP);
        } else {
            mouseUpCallbackId = EventRegistry.registerMouseUp(() -> {
                if (!isDisabledAttr()) {
                    handler.run();
                }
            });
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_MOUSEUP, mouseUpCallbackId);
        }
        return this;
    }

    public Element appendChild(Node child) {
        Dom.appendChild(this, child);
        return this;
    }

    public Element insertBefore(Node child, Node anchor) {
        Dom.insertBefore(this, child, anchor);
        return this;
    }

    /**
     * Unlinks {@code child} from this element's intrusive doubly-linked child chain in O(1).
     */
    void unlinkChild(Node child) {
        if (child.parent != this) {
            return;
        }
        Node prev = child.prevSibling;
        Node next = child.nextSibling;
        if (prev != null) {
            prev.nextSibling = next;
        } else {
            firstChild = next;
        }
        if (next != null) {
            next.prevSibling = prev;
        } else {
            lastChild = prev;
        }
        child.prevSibling = null;
        child.nextSibling = null;
        child.parent = null;
    }

    @Override
    void markRemovedAndCleanupSubtree() {
        super.markRemovedAndCleanupSubtree();
        if (clickCallbackId != 0) {
            EventRegistry.unregister(clickCallbackId);
            clickCallbackId = 0;
        }
        if (inputCallbackId != 0) {
            EventRegistry.unregister(inputCallbackId);
            inputCallbackId = 0;
        }
        if (keyDownCallbackId != 0) {
            EventRegistry.unregister(keyDownCallbackId);
            keyDownCallbackId = 0;
        }
        if (focusCallbackId != 0) {
            EventRegistry.unregister(focusCallbackId);
            focusCallbackId = 0;
        }
        if (blurCallbackId != 0) {
            EventRegistry.unregister(blurCallbackId);
            blurCallbackId = 0;
        }
        if (keyUpCallbackId != 0) {
            EventRegistry.unregister(keyUpCallbackId);
            keyUpCallbackId = 0;
        }
        if (changeCallbackId != 0) {
            EventRegistry.unregister(changeCallbackId);
            changeCallbackId = 0;
        }
        if (mouseEnterCallbackId != 0) {
            EventRegistry.unregister(mouseEnterCallbackId);
            mouseEnterCallbackId = 0;
        }
        if (mouseLeaveCallbackId != 0) {
            EventRegistry.unregister(mouseLeaveCallbackId);
            mouseLeaveCallbackId = 0;
        }
        if (mouseDownCallbackId != 0) {
            EventRegistry.unregister(mouseDownCallbackId);
            mouseDownCallbackId = 0;
        }
        if (mouseUpCallbackId != 0) {
            EventRegistry.unregister(mouseUpCallbackId);
            mouseUpCallbackId = 0;
        }
        Node child = firstChild;
        firstChild = null;
        lastChild = null;
        while (child != null) {
            Node next = child.nextSibling;
            child.parent = null;
            child.prevSibling = null;
            child.nextSibling = null;
            child.markRemovedAndCleanupSubtree();
            child = next;
        }
    }
}
