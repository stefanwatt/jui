package dev.jui.dom;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import java.util.function.Consumer;

/**
 * Retained DOM element node supporting classes, attributes, events, and child manipulation.
 */
public final class Element extends Node {
    final List<Node> children = new ArrayList<>();

    private final String tag;
    private String lastClass;
    private boolean hasLastClass;
    private final Map<String, String> lastAttrs = new HashMap<>();

    private int clickCallbackId;
    private int inputCallbackId;
    private int keyDownCallbackId;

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
        // Native keystrokes mutate `<input>`/`<textarea>` value directly on the Rust side, so
        // always emit controlled value updates (especially resets to "") rather than relying
        // on a cache that may no longer match the native attribute.
        return "value".equals(cacheKey) && ("input".equals(tag) || "textarea".equals(tag));
    }

    private static String normalizeAttrKey(String key) {
        return key.toLowerCase(Locale.ROOT);
    }

    public Element onClick(Runnable handler) {
        if (clickCallbackId != 0) {
            EventRegistry.unregister(clickCallbackId);
            clickCallbackId = 0;
        }
        if (handler == null) {
            Dom.emitUnregisterEvent(id(), EventRegistry.EVENT_CLICK);
        } else {
            clickCallbackId = EventRegistry.registerClick(handler);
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
            inputCallbackId = EventRegistry.registerInput(handler);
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
            keyDownCallbackId = EventRegistry.registerKeyDown(handler);
            Dom.emitRegisterEvent(id(), EventRegistry.EVENT_KEYDOWN, keyDownCallbackId);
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
        if (!children.isEmpty()) {
            List<Node> snapshot = new ArrayList<>(children);
            children.clear();
            for (Node child : snapshot) {
                child.markRemovedAndCleanupSubtree();
            }
        }
    }
}
