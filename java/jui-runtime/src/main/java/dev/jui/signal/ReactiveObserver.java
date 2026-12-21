package dev.jui.signal;

/**
 * Package-private reactive observer (Derived or Effect) that subscribes to ReactiveSources.
 */
interface ReactiveObserver {
    /**
     * Records a dependency on {@code source} at its current version.
     */
    void track(ReactiveSource source);

    /**
     * Called when a direct dependency definitely changed its value.
     */
    void onDependencyDirty();

    /**
     * Called when an indirect (upstream) dependency changed, so this observer may need checking.
     */
    void onDependencyCheck();
}
