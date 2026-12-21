package dev.jui.component;

import dev.jui.dom.Element;
import dev.jui.dom.Node;
import java.util.function.Supplier;

/**
 * Three-argument typed snippet receiving reactive argument suppliers.
 */
@FunctionalInterface
public interface Snippet3<A, B, C> {
    void mount(Element parent, Node anchor, Supplier<A> a, Supplier<B> b, Supplier<C> c);
}
