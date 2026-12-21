package dev.jui.dom;

/**
 * Three-argument consumer used by control-flow mounters such as {@link Dom#mountAwait}.
 */
@FunctionalInterface
public interface TriConsumer<A, B, C> {
    void accept(A a, B b, C c);
}
