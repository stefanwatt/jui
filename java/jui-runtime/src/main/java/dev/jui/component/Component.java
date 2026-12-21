package dev.jui.component;

import dev.jui.dom.Element;
import dev.jui.dom.Node;

/**
 * Contract implemented by all compiled {@code .jui} components.
 */
@FunctionalInterface
public interface Component {
    void mount(Element parent, Node anchor);

    default void mount(Element parent) {
        mount(parent, null);
    }
}
