package dev.jui.component;

import dev.jui.dom.Element;
import dev.jui.dom.Node;
import java.util.function.Supplier;

/**
 * Two-argument typed snippet receiving reactive argument suppliers.
 */
@FunctionalInterface
public interface Snippet2<A, B> {
    void mount(Element parent, Node anchor, Supplier<A> a, Supplier<B> b);
}
