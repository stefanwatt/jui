package dev.jui.dom;

import dev.jui.component.Slot;
import dev.jui.ffi.CommandBuffer;
import dev.jui.ffi.CommandSink;
import dev.jui.ffi.NativeHost;
import dev.jui.signal.Owner;
import dev.jui.signal.Signal;
import dev.jui.signal.State;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Deque;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.function.BiConsumer;
import java.util.function.Function;
import java.util.function.Supplier;

/**
 * Retained DOM factory, command-buffer coordinator, and reactive control-flow mounter ({@code #if}, {@code #each}).
 */
public final class Dom {
    /**
     * Item mounting callback for {@link #mountEach(Element, Node, Supplier, Function, EachItemMounter)}.
     */
    @FunctionalInterface
    public interface EachItemMounter<T> {
        void mount(Element parent, Node anchor, Supplier<T> item, Supplier<Integer> index);
    }

    /**
     * Mounts a resolved snippet object (e.g. {@code Snippet0}..{@code Snippet4} or {@code Slot})
     * inside a reactive render region with full compile-time type safety.
     */
    @FunctionalInterface
    public interface SnippetBinder<S> {
        void mount(S snippet, Element parent, Node anchor);
    }

    private static final CommandBuffer commandBuffer = new CommandBuffer();
    private static final Deque<MountRegion> mountRegionStack = new ArrayDeque<>();

    private static CommandSink commandSink = NativeHost::flushCommands;
    private static int nextNodeId = 1;
    private static Element rootElement = new Element(0);

    static {
        Signal.setPostFlushHook(Dom::flush);
    }

    private Dom() {}

    /**
     * Returns the virtual document root element ({@code id == 0}).
     */
    public static Element root() {
        return rootElement;
    }

    /**
     * Creates a new element node with a monotonically increasing {@code u32} ID starting at 1.
     */
    public static Element createElement(String tag) {
        Signal.checkUiThread();
        Objects.requireNonNull(tag, "tag");
        int id = nextNodeId++;
        commandBuffer.createElement(id, tag);
        return new Element(id, tag);
    }

    /**
     * Creates a new text node with the given initial text.
     */
    public static TextNode createText(String text) {
        Signal.checkUiThread();
        int id = nextNodeId++;
        commandBuffer.createText(id, text);
        return new TextNode(id);
    }

    /**
     * Creates a non-text structural anchor node used for {@code #if} and {@code #each}.
     */
    public static AnchorNode createAnchor() {
        Signal.checkUiThread();
        int id = nextNodeId++;
        commandBuffer.createAnchor(id);
        return new AnchorNode(id);
    }

    /**
     * Parses an integer from user input, returning {@code keep} for transient invalid edits
     * (such as {@code ""} or {@code "-"} while typing) instead of throwing.
     */
    public static int parseIntOrKeep(String value, int keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Integer.parseInt(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Boxed overload of {@link #parseIntOrKeep(String, int)} that preserves {@code null} fallbacks.
     */
    public static Integer parseIntOrKeep(String value, Integer keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Integer.valueOf(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Parses a long from user input, returning {@code keep} for transient invalid edits.
     */
    public static long parseLongOrKeep(String value, long keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Long.parseLong(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Boxed overload of {@link #parseLongOrKeep(String, long)} that preserves {@code null} fallbacks.
     */
    public static Long parseLongOrKeep(String value, Long keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Long.valueOf(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Parses a double from user input, returning {@code keep} for transient invalid edits.
     */
    public static double parseDoubleOrKeep(String value, double keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Double.parseDouble(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Boxed overload of {@link #parseDoubleOrKeep(String, double)} that preserves {@code null} fallbacks.
     */
    public static Double parseDoubleOrKeep(String value, Double keep) {
        if (value == null) {
            return keep;
        }
        try {
            return Double.valueOf(value.trim());
        } catch (NumberFormatException ex) {
            return keep;
        }
    }

    /**
     * Registers a scoped CSS rule with the native style engine.
     */
    public static void registerCssRule(String selector, String declarations) {
        Signal.checkUiThread();
        commandBuffer.registerCssRule(selector, declarations);
    }

    /**
     * Clears all registered CSS rules on the native host (used by hot reload).
     */
    public static void clearCssRules() {
        Signal.checkUiThread();
        commandBuffer.clearCssRules();
    }

    /**
     * Flushes all buffered DOM commands to the configured {@link CommandSink} (no-op if empty).
     */
    public static void flush() {
        Signal.checkUiThread();
        commandBuffer.flushTo(commandSink);
    }

    /**
     * Configures the command sink (defaults to {@link NativeHost#flushCommands(byte[], int)}).
     */
    public static void setCommandSink(CommandSink sink) {
        commandSink = Objects.requireNonNull(sink, "sink");
    }

    /**
     * Resets DOM, event registry, node IDs, command buffer, and reactive scheduler for deterministic unit tests.
     */
    public static void resetForTesting(CommandSink sink) {
        commandSink = Objects.requireNonNull(sink, "sink");
        nextNodeId = 1;
        rootElement = new Element(0);
        commandBuffer.clear();
        mountRegionStack.clear();
        EventRegistry.reset();
        Signal.resetForTesting();
        Signal.setPostFlushHook(Dom::flush);
    }

    /**
     * Mounts markup inside a new root {@link Owner} whose disposal automatically removes every
     * top-level DOM node inserted into {@code parent}, disposes all nested effects/owners, and
     * unregisters all subtree event listeners. Used for root mounting and in-window hot reload.
     */
    public static Owner mountTracked(Element parent, Node anchor, BiConsumer<Element, Node> mounter) {
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(mounter, "mounter");
        Owner owner = Signal.createRoot(root -> {
            MountRegion region = new MountRegion(parent);
            root.onCleanup(region::removeAll);
            mountRegionStack.push(region);
            try {
                mounter.accept(parent, anchor);
            } finally {
                mountRegionStack.pop();
            }
        });
        // Run deferred lifecycle hooks (onMount) now that the initial DOM mount has been built;
        // the scheduler commits buffered DOM commands before user effects run.
        Signal.flushPendingEffects();
        return owner;
    }

    /**
     * Reactive conditional block ({@code {#if} ... {:else} ... {/if}}).
     * Cleanly mounts/disposes branch {@link Owner}s and removes all top-level DOM nodes of the replaced branch.
     */
    public static void mountIf(
            Element parent,
            Node anchor,
            Supplier<Boolean> condition,
            BiConsumer<Element, Node> thenBranch,
            BiConsumer<Element, Node> elseBranch
    ) {
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(condition, "condition");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();

        final MountRegion[] activeRegionRef = new MountRegion[1];
        registerNestedRegionIfSameParent(parent, anchor, () -> {
            MountRegion r = activeRegionRef[0];
            return r == null ? Collections.emptyList() : List.of(r);
        });

        final Owner[] branchOwnerRef = new Owner[1];
        final Boolean[] currentBranchRef = new Boolean[1];

        hostOwner.runWith(() -> Signal.renderEffect(() -> {
            boolean next = Boolean.TRUE.equals(condition.get());
            Boolean prev = currentBranchRef[0];
            if (prev != null && prev.booleanValue() == next) {
                return;
            }
            Signal.untracked(() -> {
                if (branchOwnerRef[0] != null) {
                    branchOwnerRef[0].dispose();
                    branchOwnerRef[0] = null;
                    activeRegionRef[0] = null;
                }
                currentBranchRef[0] = next;
                BiConsumer<Element, Node> branch = next ? thenBranch : elseBranch;
                if (branch != null) {
                    Owner branchOwner = hostOwner.createChild();
                    MountRegion region = new MountRegion(parent);
                    branchOwner.onCleanup(region::removeAll);
                    branchOwnerRef[0] = branchOwner;
                    activeRegionRef[0] = region;

                    mountRegionStack.push(region);
                    try {
                        branchOwner.runWith(() -> branch.accept(parent, anchor));
                    } finally {
                        mountRegionStack.pop();
                    }
                }
                return null;
            });
        }));
    }

    /**
     * Reactive snippet render tag ({@code {@render snippet(...)}}).
     *
     * <p>Tracks the snippet reference reactively and disposes/remounts the snippet's DOM subtree
     * and {@link Owner} whenever the snippet identity changes or toggles between {@code null} and
     * non-null. Argument updates are handled by the reactive argument suppliers passed by the
     * snippet binder, so argument changes update the rendered DOM in place without remounting.
     * A {@code null} snippet renders nothing (equivalent to {@code ?.(...)}).
     */
    public static void mountRender(Element parent, Node anchor, Supplier<Slot> resolved) {
        mountRender(parent, anchor, resolved, true);
    }

    /**
     * Reactive snippet render tag with explicit null handling.
     * When {@code optional} is {@code false}, a {@code null} snippet throws a clear
     * {@link NullPointerException}; when {@code true}, it renders nothing.
     */
    public static void mountRender(Element parent, Node anchor, Supplier<Slot> resolved, boolean optional) {
        mountRender(
                parent,
                anchor,
                resolved,
                optional,
                (snippet, p, a) -> ((Slot) snippet).mount(p, a));
    }

    /**
     * Reactive typed snippet render tag ({@code {@render snippet(args...)}} and
     * {@code {@render snippet?.(args...)}}).
     */
    public static <S> void mountRender(
            Element parent,
            Node anchor,
            Supplier<S> resolved,
            boolean optional,
            SnippetBinder<S> binder
    ) {
        Signal.checkUiThread();
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(resolved, "resolved");
        Objects.requireNonNull(binder, "binder");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();

        final MountRegion[] activeRegionRef = new MountRegion[1];
        registerNestedRegionIfSameParent(parent, anchor, () -> {
            MountRegion r = activeRegionRef[0];
            return r == null ? Collections.emptyList() : List.of(r);
        });

        final Owner[] snippetOwnerRef = new Owner[1];
        final Object[] currentSnippetRef = new Object[1];
        final boolean[] initializedRef = new boolean[1];

        hostOwner.runWith(() -> Signal.renderEffect(() -> {
            S next = resolved.get();
            if (initializedRef[0] && currentSnippetRef[0] == next) {
                return;
            }
            Signal.untracked(() -> {
                if (snippetOwnerRef[0] != null) {
                    snippetOwnerRef[0].dispose();
                    snippetOwnerRef[0] = null;
                    activeRegionRef[0] = null;
                }
                initializedRef[0] = true;
                currentSnippetRef[0] = next;
                if (next == null) {
                    if (!optional) {
                        throw new NullPointerException(
                                "Cannot render a null snippet (`{@render ...}`); use `?.(...)` for an optional snippet");
                    }
                    return null;
                }
                Owner snippetOwner = hostOwner.createChild();
                MountRegion region = new MountRegion(parent);
                snippetOwner.onCleanup(region::removeAll);
                snippetOwnerRef[0] = snippetOwner;
                activeRegionRef[0] = region;
                mountRegionStack.push(region);
                try {
                    final S snippet = next;
                    snippetOwner.runWith(() -> binder.mount(snippet, parent, anchor));
                } finally {
                    mountRegionStack.pop();
                }
                return null;
            });
        }));
    }

    /**
     * Reactive keyed block ({@code {#key expr} ... {/key}}).
     * Disposes the previous branch {@link Owner} and DOM nodes and remounts {@code body} whenever the
     * key changes ({@code !Objects.equals(prevKey, nextKey)}). Always mounts on the initial run.
     */
    public static void mountKey(
            Element parent,
            Node anchor,
            Supplier<Object> keySupplier,
            BiConsumer<Element, Node> body
    ) {
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(keySupplier, "keySupplier");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();

        final MountRegion[] activeRegionRef = new MountRegion[1];
        registerNestedRegionIfSameParent(parent, anchor, () -> {
            MountRegion r = activeRegionRef[0];
            return r == null ? Collections.emptyList() : List.of(r);
        });

        final Owner[] branchOwnerRef = new Owner[1];
        final Object[] currentKeyRef = new Object[1];
        final boolean[] initializedRef = new boolean[1];

        hostOwner.runWith(() -> Signal.renderEffect(() -> {
            Object nextKey = keySupplier.get();
            if (initializedRef[0] && Objects.equals(currentKeyRef[0], nextKey)) {
                return;
            }
            Signal.untracked(() -> {
                if (branchOwnerRef[0] != null) {
                    branchOwnerRef[0].dispose();
                    branchOwnerRef[0] = null;
                    activeRegionRef[0] = null;
                }
                initializedRef[0] = true;
                currentKeyRef[0] = nextKey;
                if (body != null) {
                    Owner branchOwner = hostOwner.createChild();
                    MountRegion region = new MountRegion(parent);
                    branchOwner.onCleanup(region::removeAll);
                    branchOwnerRef[0] = branchOwner;
                    activeRegionRef[0] = region;
                    mountRegionStack.push(region);
                    try {
                        branchOwner.runWith(() -> body.accept(parent, anchor));
                    } finally {
                        mountRegionStack.pop();
                    }
                }
                return null;
            });
        }));
    }

    /**
     * Reactive keyed list reconciliation ({@code {#each items as item, i (key)} ... {/each}}).
     * Reuses existing keyed item {@link Owner}s and DOM nodes in place, updates their reactive {@code item}
     * and {@code index} suppliers, reorders via {@code INSERT_BEFORE}, mounts new keys, and disposes removed keys.
     */
    public static <T> void mountEach(
            Element parent,
            Node anchor,
            Supplier<Iterable<T>> items,
            Function<T, Object> keyFn,
            EachItemMounter<T> factory
    ) {
        mountEach(parent, anchor, items, keyFn, factory, null);
    }

    /**
     * Reactive keyed list reconciliation with an optional empty-list {@code {:else}} branch.
     *
     * <p>When the list is empty, all item entries are disposed and {@code elseBranch} is mounted
     * inside its own {@link Owner} + {@link MountRegion}. When the list becomes non-empty, the
     * {@code else} branch is disposed before mounting/reconciling items.
     *
     * <p>Duplicate keys returned by an explicit {@code keyFn} are never silently hidden: a clear
     * warning is logged to {@code System.err} by default. Set the system property
     * {@code jui.duplicateKeyMode=error} (or {@code -Djui.strictKeys=true}) to fail loudly with an
     * {@link IllegalStateException} instead, or {@code jui.duplicateKeyMode=off} to silence warnings.
     */
    public static <T> void mountEach(
            Element parent,
            Node anchor,
            Supplier<Iterable<T>> items,
            Function<T, Object> keyFn,
            EachItemMounter<T> factory,
            BiConsumer<Element, Node> elseBranch
    ) {
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(items, "items");
        Objects.requireNonNull(factory, "factory");

        Owner enclosingOwner = Signal.currentOwner();
        Owner hostOwner = enclosingOwner != null ? enclosingOwner.createChild() : Signal.createChildOwner();

        final List<EachEntry<T>> currentEntries = new ArrayList<>();
        final Map<Object, EachEntry<T>> entriesByKey = new LinkedHashMap<>();
        final Owner[] elseOwnerRef = new Owner[1];
        final MountRegion[] elseRegionRef = new MountRegion[1];

        registerNestedRegionIfSameParent(parent, anchor, () -> {
            List<MountRegion> regions = new ArrayList<>(currentEntries.size() + (elseRegionRef[0] == null ? 0 : 1));
            for (EachEntry<T> entry : currentEntries) {
                regions.add(entry.region);
            }
            if (elseRegionRef[0] != null) {
                regions.add(elseRegionRef[0]);
            }
            return regions;
        });

        hostOwner.runWith(() -> Signal.renderEffect(() -> {
            Iterable<T> iterable = items.get();
            List<T> nextItems = new ArrayList<>();
            if (iterable != null) {
                for (T item : iterable) {
                    nextItems.add(item);
                }
            }

            Signal.untracked(() -> {
                int count = nextItems.size();

                if (count == 0) {
                    // Empty list: dispose all item entries and show the {:else} branch (if any).
                    for (EachEntry<T> entry : currentEntries) {
                        entry.owner.dispose();
                    }
                    currentEntries.clear();
                    entriesByKey.clear();

                    if (elseBranch != null && elseOwnerRef[0] == null) {
                        Owner elseOwner = hostOwner.createChild();
                        MountRegion region = new MountRegion(parent);
                        elseOwner.onCleanup(region::removeAll);
                        elseOwnerRef[0] = elseOwner;
                        elseRegionRef[0] = region;
                        mountRegionStack.push(region);
                        try {
                            elseOwner.runWith(() -> elseBranch.accept(parent, anchor));
                        } finally {
                            mountRegionStack.pop();
                        }
                    }
                    return null;
                }

                // Non-empty list: dispose any active {:else} branch first.
                if (elseOwnerRef[0] != null) {
                    elseOwnerRef[0].dispose();
                    elseOwnerRef[0] = null;
                    elseRegionRef[0] = null;
                }

                List<Object> nextKeys = new ArrayList<>(count);
                Map<Object, Integer> keyOccurrences = new HashMap<>();
                Set<Object> nextKeySet = new HashSet<>(count * 2);

                for (int i = 0; i < count; i++) {
                    T item = nextItems.get(i);
                    Object rawKey = keyFn != null ? keyFn.apply(item) : item;
                    int occurrence = keyOccurrences.merge(rawKey, 1, Integer::sum) - 1;
                    if (occurrence > 0 && keyFn != null) {
                        reportDuplicateKey(rawKey, occurrence);
                    }
                    Object effectiveKey = occurrence == 0 ? rawKey : new DuplicateKey(rawKey, occurrence);
                    nextKeys.add(effectiveKey);
                    nextKeySet.add(effectiveKey);
                }

                // 1. Dispose and remove entries whose keys are no longer present
                for (Map.Entry<Object, EachEntry<T>> existing : entriesByKey.entrySet()) {
                    if (!nextKeySet.contains(existing.getKey())) {
                        existing.getValue().owner.dispose();
                    }
                }

                // 2. Reuse existing entries (updating item/index signals) and mount new entries in forward order
                List<EachEntry<T>> nextEntries = new ArrayList<>(count);
                Map<Object, EachEntry<T>> nextEntriesByKey = new LinkedHashMap<>(count * 2);

                for (int i = 0; i < count; i++) {
                    T item = nextItems.get(i);
                    Object key = nextKeys.get(i);
                    EachEntry<T> entry = entriesByKey.get(key);
                    if (entry != null) {
                        entry.itemState.set(item);
                        entry.indexState.set(i);
                    } else {
                        Node mountAnchor = findInitialMountAnchor(parent, anchor, nextKeys, i, entriesByKey);
                        Owner itemOwner = hostOwner.createChild();
                        State<T> itemState = Signal.state(item);
                        State<Integer> indexState = Signal.state(i);
                        MountRegion region = new MountRegion(parent);
                        itemOwner.onCleanup(region::removeAll);

                        entry = new EachEntry<>(itemOwner, itemState, indexState, region);
                        mountRegionStack.push(region);
                        try {
                            final State<T> itemSignal = itemState;
                            final State<Integer> indexSignal = indexState;
                            itemOwner.runWith(() -> factory.mount(parent, mountAnchor, itemSignal::get, indexSignal::get));
                        } finally {
                            mountRegionStack.pop();
                        }
                    }
                    nextEntries.add(entry);
                    nextEntriesByKey.put(key, entry);
                }

                // 3. Reconcile DOM positions back-to-front, emitting INSERT_BEFORE only when a node is out of order
                Node nextAnchor = anchor;
                List<Node> liveNodes = new ArrayList<>();
                for (int i = count - 1; i >= 0; i--) {
                    liveNodes.clear();
                    nextEntries.get(i).region.collectLiveNodes(liveNodes);
                    for (int k = liveNodes.size() - 1; k >= 0; k--) {
                        Node node = liveNodes.get(k);
                        if (!isImmediatelyBefore(parent, node, nextAnchor)) {
                            moveBefore(parent, node, nextAnchor);
                        }
                        nextAnchor = node;
                    }
                }

                currentEntries.clear();
                currentEntries.addAll(nextEntries);
                entriesByKey.clear();
                entriesByKey.putAll(nextEntriesByKey);
                return null;
            });
        }));
    }

    private static void reportDuplicateKey(Object key, int occurrence) {
        String mode = System.getProperty("jui.duplicateKeyMode", "").trim().toLowerCase(java.util.Locale.ROOT);
        boolean strict = mode.equals("error") || mode.equals("strict") || mode.equals("throw") || mode.equals("fail")
                || (mode.isEmpty() && (Boolean.getBoolean("jui.strictKeys")
                || Boolean.getBoolean("jui.strictDuplicateKeys")
                || Boolean.getBoolean("jui.devMode")));
        String message = "[JUI] Duplicate {#each} key `" + key + "` (occurrence " + (occurrence + 1)
                + "); keys returned by an explicit key expression must be unique";
        if (strict) {
            throw new IllegalStateException(message);
        }
        if (!mode.equals("off") && !mode.equals("ignore") && !mode.equals("silent")) {
            System.err.println(message);
        }
    }

    // ---- Package-private DOM mutation & emission helpers ----

    static void appendChild(Element parent, Node child) {
        Signal.checkUiThread();
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(child, "child");
        if (child.parent != null) {
            child.parent.children.remove(child);
        }
        child.parent = parent;
        parent.children.add(child);
        recordInsertedNode(parent, child);
        commandBuffer.appendChild(parent.id(), child.id());
    }

    static void insertBefore(Element parent, Node child, Node anchor) {
        Signal.checkUiThread();
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(child, "child");
        if (child == anchor) {
            return;
        }
        linkChildBefore(parent, child, anchor);
        recordInsertedNode(parent, child);
        commandBuffer.insertBefore(parent.id(), child.id(), anchor == null ? 0 : anchor.id());
    }

    private static void moveBefore(Element parent, Node child, Node anchor) {
        Signal.checkUiThread();
        if (child == anchor) {
            return;
        }
        linkChildBefore(parent, child, anchor);
        commandBuffer.insertBefore(parent.id(), child.id(), anchor == null ? 0 : anchor.id());
    }

    private static void linkChildBefore(Element parent, Node child, Node anchor) {
        if (child.parent != null) {
            child.parent.children.remove(child);
        }
        child.parent = parent;
        if (anchor == null) {
            parent.children.add(child);
        } else {
            int idx = parent.children.indexOf(anchor);
            if (idx >= 0) {
                parent.children.add(idx, child);
            } else {
                parent.children.add(child);
            }
        }
    }

    private static void recordInsertedNode(Element parent, Node child) {
        MountRegion top = mountRegionStack.peek();
        if (top != null && top.targetParent == parent) {
            top.recordNode(child);
        }
    }

    private static void registerNestedRegionIfSameParent(
            Element parent,
            Node anchor,
            Supplier<List<MountRegion>> childRegionsSupplier
    ) {
        MountRegion top = mountRegionStack.peek();
        if (top != null && top.targetParent == parent) {
            top.recordChildRegionsBefore(anchor, childRegionsSupplier);
        }
    }

    private static <T> Node findInitialMountAnchor(
            Element parent,
            Node fallbackAnchor,
            List<Object> nextKeys,
            int currentIndex,
            Map<Object, EachEntry<T>> oldEntriesByKey
    ) {
        List<Node> temp = new ArrayList<>();
        for (int j = currentIndex + 1; j < nextKeys.size(); j++) {
            EachEntry<T> existing = oldEntriesByKey.get(nextKeys.get(j));
            if (existing != null) {
                temp.clear();
                existing.region.collectLiveNodes(temp);
                if (!temp.isEmpty() && temp.get(0).parent == parent) {
                    return temp.get(0);
                }
            }
        }
        return fallbackAnchor;
    }

    private static boolean isImmediatelyBefore(Element parent, Node node, Node anchor) {
        List<Node> children = parent.children;
        int nodeIdx = children.indexOf(node);
        if (nodeIdx < 0) {
            return false;
        }
        if (anchor == null) {
            return nodeIdx == children.size() - 1;
        }
        int anchorIdx = children.indexOf(anchor);
        return anchorIdx >= 0 && nodeIdx + 1 == anchorIdx;
    }

    static void emitRemoveNode(int nodeId) {
        Signal.checkUiThread();
        commandBuffer.removeNode(nodeId);
    }

    static void emitSetText(int nodeId, String text) {
        Signal.checkUiThread();
        commandBuffer.setText(nodeId, text);
    }

    static void emitSetClass(int nodeId, String className) {
        Signal.checkUiThread();
        commandBuffer.setClass(nodeId, className);
    }

    static void emitSetAttr(int nodeId, String key, String value) {
        Signal.checkUiThread();
        commandBuffer.setAttr(nodeId, key, value);
    }

    static void emitRemoveAttr(int nodeId, String key) {
        Signal.checkUiThread();
        commandBuffer.removeAttr(nodeId, key);
    }

    static void emitRegisterEvent(int nodeId, byte eventType, int callbackId) {
        Signal.checkUiThread();
        commandBuffer.registerEvent(nodeId, eventType, callbackId);
    }

    static void emitUnregisterEvent(int nodeId, byte eventType) {
        Signal.checkUiThread();
        commandBuffer.unregisterEvent(nodeId, eventType);
    }

    // ---- Internal helper types ----

    private record DuplicateKey(Object key, int occurrence) {}

    private static final class EachEntry<T> {
        final Owner owner;
        final State<T> itemState;
        final State<Integer> indexState;
        final MountRegion region;

        EachEntry(Owner owner, State<T> itemState, State<Integer> indexState, MountRegion region) {
            this.owner = owner;
            this.itemState = itemState;
            this.indexState = indexState;
            this.region = region;
        }
    }

    private static final class MountRegion {
        final Element targetParent;
        final List<Object> entries = new ArrayList<>();

        MountRegion(Element targetParent) {
            this.targetParent = targetParent;
        }

        void recordNode(Node node) {
            if (!entries.contains(node)) {
                entries.add(node);
            }
        }

        void recordChildRegionsBefore(Node anchor, Supplier<List<MountRegion>> supplier) {
            if (anchor != null) {
                int idx = entries.indexOf(anchor);
                if (idx >= 0) {
                    entries.add(idx, supplier);
                    return;
                }
            }
            entries.add(supplier);
        }

        void removeAll() {
            for (Object entry : entries) {
                if (entry instanceof Node node) {
                    node.remove();
                }
            }
            entries.clear();
        }

        @SuppressWarnings("unchecked")
        void collectLiveNodes(List<Node> out) {
            for (Object entry : entries) {
                if (entry instanceof Node node) {
                    if (!node.isRemoved() && node.parent == targetParent) {
                        out.add(node);
                    }
                } else if (entry instanceof Supplier<?> supplier) {
                    List<MountRegion> children = ((Supplier<List<MountRegion>>) supplier).get();
                    if (children != null) {
                        for (MountRegion child : children) {
                            if (child != null) {
                                child.collectLiveNodes(out);
                            }
                        }
                    }
                }
            }
        }
    }
}
