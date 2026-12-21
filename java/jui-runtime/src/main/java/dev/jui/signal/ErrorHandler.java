package dev.jui.signal;

/**
 * Error boundary callback invoked with the caught error and a reset handle that remounts the
 * boundary's primary subtree.
 */
@FunctionalInterface
public interface ErrorHandler {
    void handle(Throwable error, Runnable reset);
}
