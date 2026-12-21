package dev.jui.component;

import dev.jui.dom.Element;
import dev.jui.dom.Node;
import java.util.function.Supplier;

/**
 * Four-argument typed snippet receiving reactive argument suppliers.
 */
@FunctionalInterface
public interface Snippet4<A, B, C, D> {
    void mount(Element parent, Node anchor, Supplier<A> a, Supplier<B> b, Supplier<C> c, Supplier<D> d);
}
