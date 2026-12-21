package dev.jui.dom;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

/**
 * Retained DOM element node supporting classes, attributes, events, and child manipulation.
 */
public final class Element extends Node {
    final List<Node> children = new ArrayList<>();

    private int clickCallbackId;
    private int inputCallbackId;
    private int keyDownCallbackId;

    Element(int id) {
        super(id);
    }

    public Element setClass(String className) {
        Dom.emitSetClass(id(), className);
        return this;
    }

    public Element setAttr(String key, String value) {
        Dom.emitSetAttr(id(), key, value);
        return this;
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
