package dev.jui.dom;

import dev.jui.signal.Owner;
import dev.jui.signal.Signal;
import java.util.Objects;
import java.util.function.BiConsumer;

/**
 * Manages keyed/tagged exclusive branches mounted before a trailing {@link Node} anchor.
 *
 * <p>Each manager owns a stable internal range pair {@code (startAnchor, endAnchor)} inserted
 * immediately before the trailing anchor. Because those boundaries are stable for the lifetime of
 * the manager, clearing or moving the active branch is an O(1)-setup contiguous sibling walk from
 * {@code startAnchor.nextSibling} to {@code endAnchor}, even when a branch's first child is an
 * empty nested {@code {#if}} or {@code {#each}} fragment. No recursive region collection or mutable
 * start pointers are needed.
 *
 * <p>Only one branch key is active at a time: mounting a branch replaces (disposes and clears) any
 * previously active branch.
 */
public final class BranchManager<K> {
    private final Element parent;
    private final Node trailingAnchor;
    private final AnchorNode startAnchor;
    private final AnchorNode endAnchor;
    private final Owner hostOwner;

    private K activeKey;
    private boolean hasActive;
    private Owner activeOwner;

    /**
     * Creates a branch manager whose stable range lives directly before {@code trailingAnchor}
     * (or at the end of {@code parent} when {@code trailingAnchor} is {@code null}). The manager
     * registers a cleanup on {@code hostOwner} so disposing the host removes all branch DOM and
     * unlinks the range anchors.
     */
    public BranchManager(Element parent, Node trailingAnchor, Owner hostOwner) {
        this.parent = Objects.requireNonNull(parent, "parent");
        this.trailingAnchor = trailingAnchor;
        this.hostOwner = Objects.requireNonNull(hostOwner, "hostOwner");
        Signal.checkUiThread();

        this.startAnchor = AnchorNode.rangeBoundary();
        this.endAnchor = AnchorNode.rangeBoundary();
        Dom.insertInternalBefore(parent, startAnchor, trailingAnchor);
        Dom.insertInternalBefore(parent, endAnchor, trailingAnchor);
        hostOwner.onCleanup(this::dispose);
    }

    /**
     * Returns whether a branch is currently mounted (possibly an empty branch for a null mounter).
     */
    public boolean hasActiveBranch() {
        return hasActive;
    }

    /**
     * Returns whether the currently mounted branch has the given key.
     */
    public boolean isActive(K key) {
        return hasActive && Objects.equals(activeKey, key);
    }

    /**
     * Returns the active branch key, or {@code null} when no branch is mounted.
     */
    public K activeKey() {
        return hasActive ? activeKey : null;
    }

    /**
     * Disposes and clears the previously active branch, then mounts {@code mounter} as the new
     * active branch keyed by {@code key}. Passing a {@code null} mounter records an active empty
     * branch (so switching to the same key is a no-op) without mounting DOM nodes.
     */
    public void mount(K key, BiConsumer<Element, Node> mounter) {
        Signal.checkUiThread();
        clearActive();
        activeKey = key;
        hasActive = true;
        if (mounter == null) {
            return;
        }
        Owner branchOwner = hostOwner.createChild();
        activeOwner = branchOwner;
        Dom.pushNonTrackingRegion();
        try {
            branchOwner.runWith(() -> mounter.accept(parent, endAnchor));
        } finally {
            Dom.popNonTrackingRegion();
        }
    }

    /**
     * Disposes and removes the active branch DOM content while retaining the stable range anchors
     * for future mounts.
     */
    public void clearActive() {
        Owner owner = activeOwner;
        activeOwner = null;
        try {
            if (owner != null) {
                owner.dispose();
            }
        } finally {
            Dom.clearRangeContent(parent, startAnchor, endAnchor);
            hasActive = false;
            activeKey = null;
        }
    }

    /**
     * Moves the manager's complete DOM range (its boundaries and everything between them) before
     * {@code target} in a single contiguous sibling walk.
     */
    public void moveBefore(Node target) {
        Signal.checkUiThread();
        Dom.moveRangeBefore(parent, startAnchor, endAnchor, target);
    }

    /**
     * Removes all active branch DOM content and unlinks the stable range anchors. Called
     * automatically when {@code hostOwner} is disposed; safe to call more than once.
     */
    public void dispose() {
        clearActive();
        if (startAnchor.parent == parent || endAnchor.parent == parent) {
            Dom.removeRange(parent, startAnchor, endAnchor);
        }
    }
}
