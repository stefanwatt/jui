package dev.jui.component;

import dev.jui.dom.Element;
import dev.jui.dom.Node;
import java.util.function.Supplier;

/**
 * One-argument typed snippet receiving reactive argument suppliers.
 */
@FunctionalInterface
public interface Snippet1<A> {
    void mount(Element parent, Node anchor, Supplier<A> a);
}
