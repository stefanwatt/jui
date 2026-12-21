package dev.jui.dom;

/**
 * Base class for retained DOM nodes mirrored on the native GPUI host.
 */
public sealed class Node permits Element, TextNode, AnchorNode {
    private final int id;
    Element parent;
    boolean removed;

    Node(int id) {
        this.id = id;
    }

    public int id() {
        return id;
    }

    boolean isRemoved() {
        return removed;
    }

    /**
     * Removes this node (and its subtree, if an {@link Element}) from the DOM,
     * cleaning up all registered event handlers and emitting a {@code REMOVE_NODE} command.
     */
    public void remove() {
        if (removed || id == 0) {
            return;
        }
        if (parent != null) {
            parent.children.remove(this);
            parent = null;
        }
        markRemovedAndCleanupSubtree();
        Dom.emitRemoveNode(id);
    }

    void markRemovedAndCleanupSubtree() {
        removed = true;
        parent = null;
    }
}
