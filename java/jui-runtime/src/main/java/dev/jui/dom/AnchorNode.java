package dev.jui.dom;

/**
 * Retained non-text structural anchor node (used for {@code #if} / {@code #each} markers).
 * Emits {@code CREATE_ANCHOR} and renders nothing on the native host without affecting text coalescing.
 */
public final class AnchorNode extends Node {
    AnchorNode(int id) {
        super(id);
    }
}
