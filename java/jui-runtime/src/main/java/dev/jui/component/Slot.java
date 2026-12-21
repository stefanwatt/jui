package dev.jui.component;

import dev.jui.dom.Element;
import dev.jui.dom.Node;

/**
 * Child content slot passed to a component via {@code <slot />}.
 */
@FunctionalInterface
public interface Slot {
    void mount(Element parent, Node anchor);
}
