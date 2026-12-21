package dev.jui.dom;

/**
 * Retained non-text structural anchor node (used for {@code #if} / {@code #each} markers).
 * Emits {@code CREATE_ANCHOR} and renders nothing on the native host without affecting text coalescing.
 */
public final class AnchorNode extends Node {
    AnchorNode(int id) {
        super(id);
    }

    /**
     * Creates an internal range-boundary anchor that lives in the Java sibling chain as a stable
     * boundary marker without allocating a native node. Internal anchors are never emitted in
     * commands; DOM operations resolve a position through them to the next real sibling.
     */
    static AnchorNode rangeBoundary() {
        return new AnchorNode(0, true);
    }

    AnchorNode(int id, boolean internal) {
        super(id, internal);
    }
}
