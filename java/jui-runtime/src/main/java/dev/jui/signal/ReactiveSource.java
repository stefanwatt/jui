package dev.jui.signal;

/**
 * Package-private reactive source (State or Derived) that tracks subscribers and a monotonic version.
 */
interface ReactiveSource {
    long version();

    void addSubscriber(ReactiveObserver observer);

    void removeSubscriber(ReactiveObserver observer);

    /**
     * Ensures this source's cached value and version are up to date (no-op for State, lazy recompute for Derived).
     */
    void updateIfNeeded();
}
