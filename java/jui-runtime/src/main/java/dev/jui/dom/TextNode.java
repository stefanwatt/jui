package dev.jui.dom;

import java.util.Objects;

/**
 * Retained DOM text node.
 */
public final class TextNode extends Node {
    private String lastText;

    TextNode(int id) {
        super(id);
    }

    public TextNode setText(String text) {
        if (Objects.equals(lastText, text)) {
            return this;
        }
        lastText = text;
        Dom.emitSetText(id(), text);
        return this;
    }
}
