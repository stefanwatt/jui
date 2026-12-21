package dev.jui.signal;

/**
 * Execution phase for reactive effects.
 *
 * <p>{@link #RENDER} effects update DOM bindings and control-flow blocks and are always flushed
 * before {@link #USER} effects. {@link #USER} effects run after render effects have queued their
 * DOM mutations (and the DOM has been committed), and may trigger another render pass if they
 * mutate state read by a render effect.
 */
public enum EffectPhase {
    /** Template bindings, dynamic attributes/classes, and control-flow blocks. */
    RENDER,
    /** User-authored {@code $effect(...)} side effects. */
    USER
}
