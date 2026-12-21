package dev.jui.component;

/**
 * Handle for a mounted component/programmatic DOM tree. Calling {@link #unmount()} disposes the
 * mounted owner tree (effects, lifecycle cleanups, context, and DOM nodes).
 */
@FunctionalInterface
public interface MountHandle {
    /**
     * Unmounts the tree and releases all owned effects, listeners, and DOM nodes.
     */
    void unmount();
}
