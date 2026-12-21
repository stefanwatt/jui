package dev.jui.dom;

/**
 * Base class for retained DOM nodes mirrored on the native GPUI host.
 *
 * <p>Sibling relationships are stored as intrusive doubly-linked pointers on each node and only
 * the first/last child pointers live on the parent {@link Element}. All structural operations
 * ({@code appendChild}, {@code insertBefore}, {@code moveBefore}, {@code remove}) are therefore
 * O(1) pointer updates.
 */
public sealed class Node permits Element, TextNode, AnchorNode {
    private final int id;
    Element parent;
    Node prevSibling;
    Node nextSibling;
    boolean removed;
    final boolean internal;

    Node(int id) {
        this(id, false);
    }

    Node(int id, boolean internal) {
        this.id = id;
        this.internal = internal;
    }

    public int id() {
        return id;
    }

    boolean isRemoved() {
        return removed;
    }

    boolean isInternal() {
        return internal;
    }

    /**
     * Removes this node (and its subtree, if an {@link Element}) from the DOM,
     * cleaning up all registered event handlers and emitting a {@code REMOVE_NODE} command.
     */
    public void remove() {
        if (removed) {
            return;
        }
        if (internal) {
            if (parent != null) {
                parent.unlinkChild(this);
            }
            markRemovedAndCleanupSubtree();
            return;
        }
        if (id == 0) {
            return;
        }
        dev.jui.signal.Signal.checkUiThread();
        if (parent != null) {
            parent.unlinkChild(this);
        }
        markRemovedAndCleanupSubtree();
        Dom.emitRemoveNode(id);
    }

    void markRemovedAndCleanupSubtree() {
        removed = true;
        parent = null;
        prevSibling = null;
        nextSibling = null;
    }
}
