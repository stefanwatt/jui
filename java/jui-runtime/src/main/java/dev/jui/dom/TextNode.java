package dev.jui.dom;

/**
 * Retained DOM text node (also used with empty string as a structural anchor for {@code #if} / {@code #each}).
 */
public final class TextNode extends Node {
    TextNode(int id) {
        super(id);
    }

    public TextNode setText(String text) {
        Dom.emitSetText(id(), text);
        return this;
    }
}
