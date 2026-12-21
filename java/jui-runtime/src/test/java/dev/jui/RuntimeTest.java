package dev.jui;

import dev.jui.component.Component;
import dev.jui.component.Lifecycle;
import dev.jui.component.MountHandle;
import dev.jui.component.Slot;
import dev.jui.component.Snippet0;
import dev.jui.component.Snippet1;
import dev.jui.component.Snippet2;
import dev.jui.component.Snippet3;
import dev.jui.component.Snippet4;
import dev.jui.context.Context;
import dev.jui.context.ContextKey;
import dev.jui.dom.Dom;
import dev.jui.dom.AnchorNode;
import dev.jui.dom.BranchManager;
import dev.jui.dom.Element;
import dev.jui.dom.EventRegistry;
import dev.jui.dom.InputEvent;
import dev.jui.dom.KeyEvent;
import dev.jui.dom.Node;
import dev.jui.dom.TextNode;
import dev.jui.ffi.CommandBuffer;
import dev.jui.signal.Binding;
import dev.jui.signal.Derived;
import dev.jui.signal.Effect;
import dev.jui.signal.EffectPhase;
import dev.jui.signal.Owner;
import dev.jui.signal.ReactiveList;
import dev.jui.signal.ReactiveMap;
import dev.jui.signal.ReactiveSet;
import dev.jui.signal.Resource;
import dev.jui.signal.Signal;
import dev.jui.signal.State;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Random;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.Supplier;

/**
 * Standalone zero-dependency test suite for {@code dev.jui} runtime.
 */
public final class RuntimeTest {
    private static int passed = 0;
    private static int failed = 0;

    public static void main(String[] args) {
        run("testStateAndEqualityCheck", RuntimeTest::testStateAndEqualityCheck);
        run("testBindingFactoriesUpdateAndReadOnlyReset", RuntimeTest::testBindingFactoriesUpdateAndReadOnlyReset);
        run("testDerivedLazyMemoizedAndDiamondGlitchFree", RuntimeTest::testDerivedLazyMemoizedAndDiamondGlitchFree);
        run("testDerivedCycleDetection", RuntimeTest::testDerivedCycleDetection);
        run("testDerivedDisconnectsFromUpstreamWhenUnobserved", RuntimeTest::testDerivedDisconnectsFromUpstreamWhenUnobserved);
        run("testDerivedExceptionCachingAndRecovery", RuntimeTest::testDerivedExceptionCachingAndRecovery);
        run("testEffectDynamicDepsCleanupAndDispose", RuntimeTest::testEffectDynamicDepsCleanupAndDispose);
        run("testEffectCleanupSupplierAndOnCleanup", RuntimeTest::testEffectCleanupSupplierAndOnCleanup);
        run("testEffectPhaseOrderingAndDomCommitBeforeUserEffects", RuntimeTest::testEffectPhaseOrderingAndDomCommitBeforeUserEffects);
        run("testEffectRootFlushSyncTrackingAndCustomEquality", RuntimeTest::testEffectRootFlushSyncTrackingAndCustomEquality);
        run("testUiThreadConfinementAndEventDispatchUntracked", RuntimeTest::testUiThreadConfinementAndEventDispatchUntracked);
        run("testBatchCoalescingAndSingleDomFlush", RuntimeTest::testBatchCoalescingAndSingleDomFlush);
        run("testOwnerHierarchyAndUntracked", RuntimeTest::testOwnerHierarchyAndUntracked);
        run("testContextApiOwnerIsolationAndLazyAllocation", RuntimeTest::testContextApiOwnerIsolationAndLazyAllocation);
        run("testLifecycleOnMountOnDestroyMountHandleAndBranchCleanup", RuntimeTest::testLifecycleOnMountOnDestroyMountHandleAndBranchCleanup);
        run("testReactiveListFineGrained", RuntimeTest::testReactiveListFineGrained);
        run("testReactiveMapFineGrainedAndNoMissingKeyAllocation", RuntimeTest::testReactiveMapFineGrainedAndNoMissingKeyAllocation);
        run("testReactiveSetFineGrainedAndNoMissingKeyAllocation", RuntimeTest::testReactiveSetFineGrainedAndNoMissingKeyAllocation);
        run("testCommandBufferExactByteLayoutAllOpcodes", RuntimeTest::testCommandBufferExactByteLayoutAllOpcodes);
        run("testEventsAndSubtreeCleanup", RuntimeTest::testEventsAndSubtreeCleanup);
        run("testFocusBlurKeyUpEventsAndKeyEventModifiers", RuntimeTest::testFocusBlurKeyUpEventsAndKeyEventModifiers);
        run("testChangeAndMouseEvents", RuntimeTest::testChangeAndMouseEvents);
        run("testDomDiffCachesAndNewOpcodes", RuntimeTest::testDomDiffCachesAndNewOpcodes);
        run("testControlledInputResetEdgeCase", RuntimeTest::testControlledInputResetEdgeCase);
        run("testMountIfTogglingAndDisposal", RuntimeTest::testMountIfTogglingAndDisposal);
        run("testMountIfFragmentAndNestedSameParent", RuntimeTest::testMountIfFragmentAndNestedSameParent);
        run("testMountEachKeyedReconciliation", RuntimeTest::testMountEachKeyedReconciliation);
        run("testMountEachDuplicateKeys", RuntimeTest::testMountEachDuplicateKeys);
        run("testMountEachElseBranchToggling", RuntimeTest::testMountEachElseBranchToggling);
        run("testMountEachDuplicateExplicitKeysStrictMode", RuntimeTest::testMountEachDuplicateExplicitKeysStrictMode);
        run("testMountEach1000ItemReconciliationStress", RuntimeTest::testMountEach1000ItemReconciliationStress);
        run("testBranchManagerRangeMoveAndDispose", RuntimeTest::testBranchManagerRangeMoveAndDispose);
        run("testMountKeyRemountsAndDisposesBranch", RuntimeTest::testMountKeyRemountsAndDisposesBranch);
        run("testSnippetInterfacesAndMountRenderReactivity", RuntimeTest::testSnippetInterfacesAndMountRenderReactivity);
        run("testMountAwaitCompletedPendingStaleCatchAndUnwrap", RuntimeTest::testMountAwaitCompletedPendingStaleCatchAndUnwrap);
        run("testMountBoundarySyncAndEffectErrorsDisposeAndReset", RuntimeTest::testMountBoundarySyncAndEffectErrorsDisposeAndReset);
        run("testMountBoundaryFailedSnippetErrorsPropagateToParent", RuntimeTest::testMountBoundaryFailedSnippetErrorsPropagateToParent);
        run("testSignalCreateSubscriberRefcountUpdateAndDeferredStop", RuntimeTest::testSignalCreateSubscriberRefcountUpdateAndDeferredStop);
        run("testResourceTelemetryReloadStaleCancellationAndErrorUnwrap", RuntimeTest::testResourceTelemetryReloadStaleCancellationAndErrorUnwrap);
        run("testSlice1CounterAndTodoRowEndToEnd", RuntimeTest::testSlice1CounterAndTodoRowEndToEnd);
        run("testDevSessionHotReloadAndErrorOverlay", RuntimeTest::testDevSessionHotReloadAndErrorOverlay);
        run("testDevSessionReloadClearsCssRulesAcross20Generations", RuntimeTest::testDevSessionReloadClearsCssRulesAcross20Generations);

        System.out.println();
        System.out.println("========================================");
        System.out.println("JUI Runtime Tests: " + passed + " passed, " + failed + " failed");
        System.out.println("========================================");
        if (failed > 0) {
            System.exit(1);
        }
    }

    private static void run(String name, Runnable test) {
        try {
            test.run();
            passed++;
            System.out.println("  [PASS] " + name);
        } catch (Throwable t) {
            failed++;
            System.err.println("  [FAIL] " + name + ": " + t.getMessage());
            t.printStackTrace(System.err);
        }
    }

    // =========================================================================
    // 1. Signal Tests
    // =========================================================================

    private static void testStateAndEqualityCheck() {
        RecordingSink sink = resetRuntime();

        State<Integer> count = Signal.state(0);
        AtomicInteger runs = new AtomicInteger();
        List<Integer> observed = new ArrayList<>();

        Effect eff = Signal.effect(() -> {
            runs.incrementAndGet();
            observed.add(count.get());
        });

        assertEquals(1, runs.get(), "effect runs immediately");
        assertEquals(List.of(0), observed, "initial value");

        // Setting the same value MUST NOT trigger notifications
        count.set(0);
        assertEquals(1, runs.get(), "equal set should not re-run effect");

        // update returns new value and triggers effect
        int next = count.update(v -> v + 5);
        assertEquals(5, next, "update return value");
        assertEquals(2, runs.get(), "effect re-runs on change");
        assertEquals(List.of(0, 5), observed, "observed values");

        // Null equality check
        State<String> nullable = Signal.state(null);
        AtomicInteger nullRuns = new AtomicInteger();
        Effect eff2 = Signal.effect(() -> {
            nullable.get();
            nullRuns.incrementAndGet();
        });
        assertEquals(1, nullRuns.get(), "initial null effect run");
        nullable.set(null);
        assertEquals(1, nullRuns.get(), "null -> null should not re-run");
        nullable.set("hello");
        assertEquals(2, nullRuns.get(), "null -> hello should re-run");
        nullable.set("hello");
        assertEquals(2, nullRuns.get(), "hello -> hello should not re-run");

        eff.dispose();
        eff2.dispose();
        assertEquals(0, sink.flushCount(), "no DOM commands were emitted");
    }

    private static void testBindingFactoriesUpdateAndReadOnlyReset() {
        resetRuntime();

        // Binding.of(getter, setter)
        State<Integer> backing = Signal.state(1);
        Binding<Integer> bound = Binding.of(backing::get, backing::set);
        assertEquals(1, bound.get(), "Binding.of initial get");
        bound.set(10);
        assertEquals(10, backing.get(), "Binding.of set forwards to setter");
        assertEquals(15, bound.update(v -> v + 5), "Binding.of update return");
        assertEquals(15, bound.get(), "Binding.of update get");

        // Binding.ofState shares reactive state and notifies effects
        State<String> name = Signal.state("a");
        Binding<String> stateBinding = Binding.ofState(name);
        List<String> seen = new ArrayList<>();
        Effect eff = Signal.effect(() -> seen.add(stateBinding.get()));
        assertEquals(List.of("a"), seen, "ofState effect initial");
        stateBinding.set("b");
        assertEquals(List.of("a", "b"), seen, "ofState effect tracks state");
        assertEquals("b", name.get(), "ofState set forwards to State");
        assertEquals("bc", stateBinding.update(v -> v + "c"), "ofState update return");
        assertEquals("bc", name.get(), "ofState update writes state");
        eff.dispose();

        // Binding.local is backed by an internal State
        Binding<Integer> local = Binding.local(3);
        assertEquals(3, local.get(), "local initial");
        assertEquals(4, local.update(v -> v + 1), "local update");
        assertEquals(4, local.get(), "local after update");
        local.set(9);
        assertEquals(9, local.get(), "local set");

        // Binding.fromReadOnly allows local override but resets when parent changes
        State<String> parent = Signal.state("parent-1");
        Binding<String> readOnly = Binding.fromReadOnly(parent::get, () -> "fallback");
        assertEquals("parent-1", readOnly.get(), "fromReadOnly initial");
        readOnly.set("local");
        assertEquals("local", readOnly.get(), "local override sticks while parent unchanged");
        parent.set("parent-2");
        assertEquals("parent-2", readOnly.get(), "parent change resets local override");
        readOnly.update(v -> v + "!" );
        assertEquals("parent-2!", readOnly.get(), "local update after reset");
        parent.set("parent-3");
        assertEquals("parent-3", readOnly.get(), "subsequent parent change resets again");

        // Parent changes drive effects reading fromReadOnly bindings
        State<Integer> parentNum = Signal.state(1);
        Binding<Integer> roNum = Binding.fromReadOnly(parentNum::get, () -> 0);
        List<Integer> roSeen = new ArrayList<>();
        Effect roEff = Signal.effect(() -> roSeen.add(roNum.get()));
        roNum.set(99);
        assertEquals(List.of(1, 99), roSeen, "local override notifies effect");
        parentNum.set(2);
        assertEquals(List.of(1, 99, 2), roSeen, "parent change resets and notifies effect");
        roEff.dispose();
    }

    private static void testDerivedLazyMemoizedAndDiamondGlitchFree() {
        resetRuntime();

        State<Integer> a = Signal.state(1);
        AtomicInteger bComputes = new AtomicInteger();
        AtomicInteger cComputes = new AtomicInteger();
        AtomicInteger dComputes = new AtomicInteger();

        Derived<Integer> b = Signal.derived(() -> {
            bComputes.incrementAndGet();
            return a.get() * 2;
        });
        Derived<Integer> c = Signal.derived(() -> {
            cComputes.incrementAndGet();
            return a.get() * 3;
        });
        Derived<Integer> d = Signal.derived(() -> {
            dComputes.incrementAndGet();
            return b.get() + c.get();
        });

        // Lazy: nothing computed before first get()
        assertEquals(0, bComputes.get(), "b should be lazy");
        assertEquals(0, cComputes.get(), "c should be lazy");
        assertEquals(0, dComputes.get(), "d should be lazy");

        assertEquals(5, d.get(), "1*2 + 1*3 == 5");
        assertEquals(1, bComputes.get(), "b computed once");
        assertEquals(1, cComputes.get(), "c computed once");
        assertEquals(1, dComputes.get(), "d computed once");

        // Memoized: repeated get() does not recompute
        assertEquals(5, d.get(), "memoized value");
        assertEquals(1, dComputes.get(), "d should not recompute when clean");

        // Diamond with effect: glitch-free!
        List<Integer> seenByEffect = new ArrayList<>();
        Effect eff = Signal.effect(() -> seenByEffect.add(d.get()));
        assertEquals(List.of(5), seenByEffect, "initial effect sees 5");
        assertEquals(1, dComputes.get(), "effect reading clean derived does not recompute");

        a.set(2);
        assertEquals(List.of(5, 10), seenByEffect, "diamond updates glitch-free in single run (2*2 + 2*3 = 10)");
        assertEquals(2, bComputes.get(), "b computed twice");
        assertEquals(2, cComputes.get(), "c computed twice");
        assertEquals(2, dComputes.get(), "d computed twice (no glitch intermediate)");

        // Equality cutoff on Derived: downstream derived + effect MUST NOT re-run when intermediate value stays equal
        State<Integer> num = Signal.state(2);
        AtomicInteger parityComputes = new AtomicInteger();
        AtomicInteger labelComputes = new AtomicInteger();
        AtomicInteger labelEffectRuns = new AtomicInteger();

        Derived<Boolean> isEven = Signal.derived(() -> {
            parityComputes.incrementAndGet();
            return num.get() % 2 == 0;
        });
        Derived<String> label = Signal.derived(() -> {
            labelComputes.incrementAndGet();
            return isEven.get() ? "even" : "odd";
        });
        Effect labelEff = Signal.effect(() -> {
            label.get();
            labelEffectRuns.incrementAndGet();
        });
        assertEquals(1, parityComputes.get(), "parity init");
        assertEquals(1, labelComputes.get(), "label init");
        assertEquals(1, labelEffectRuns.get(), "effect init");

        // 2 -> 4: still even!
        num.set(4);
        assertEquals(2, parityComputes.get(), "parity recomputes");
        assertEquals(1, labelComputes.get(), "label skipped because isEven stayed true");
        assertEquals(1, labelEffectRuns.get(), "effect skipped because label stayed 'even'");

        // 4 -> 5: now odd!
        num.set(5);
        assertEquals(3, parityComputes.get(), "parity recomputes");
        assertEquals(2, labelComputes.get(), "label recomputes");
        assertEquals(2, labelEffectRuns.get(), "effect runs for odd");
        assertEquals("odd", label.get(), "label is odd");

        eff.dispose();
        labelEff.dispose();
    }

    private static void testDerivedCycleDetection() {
        resetRuntime();
        java.util.concurrent.atomic.AtomicReference<Derived<Integer>> ref =
                new java.util.concurrent.atomic.AtomicReference<>();
        ref.set(Signal.derived(() -> ref.get().get() + 1));

        boolean threw = false;
        try {
            ref.get().get();
        } catch (IllegalStateException expected) {
            threw = true;
        }
        assertTrue(threw, "circular Derived must throw IllegalStateException");
    }

    private static void testDerivedDisconnectsFromUpstreamWhenUnobserved() {
        resetRuntime();

        State<Integer> base = Signal.state(1);
        State<Boolean> show = Signal.state(true);
        AtomicInteger baseComputes = new AtomicInteger();
        Derived<Integer> doubled = Signal.derived(() -> {
            baseComputes.incrementAndGet();
            return base.get() * 2;
        });

        Element parent = Dom.createElement("div");
        Dom.root().appendChild(parent);
        AnchorNode anchor = Dom.createAnchor();
        parent.appendChild(anchor);

        Signal.createRoot(root -> Dom.mountIf(
                parent,
                anchor,
                show::get,
                (p, a) -> {
                    Element span = Dom.createElement("span");
                    TextNode text = Dom.createText("");
                    span.appendChild(text);
                    Signal.renderEffect(() -> text.setText("d=" + doubled.get()));
                    p.insertBefore(span, a);
                },
                null
        ));
        Dom.flush();

        assertEquals(1, baseComputes.get(), "derived computed once while branch mounted");
        assertEquals(1, subscriberCount(base), "base has the derived as subscriber while mounted");

        // Disposing the {#if} branch must cascade-disconnect Derived from parent State.
        show.set(false);
        assertEquals(0, subscriberCount(doubled), "derived has no subscribers after branch disposal");
        assertEquals(0, subscriberCount(base), "parent State has 0 subscribers after branch disposal");

        // Re-reading a disconnected Derived recomputes cleanly.
        base.set(2);
        assertEquals(4, doubled.get(), "disconnected derived recomputes from current base");
        assertEquals(2, baseComputes.get(), "derived recomputed after reconnection read");
        assertEquals(1, subscriberCount(base), "upstream resubscribed on direct derived read");

        // Reading inside an active observer subscribes that observer; disposing it releases upstream again.
        AtomicInteger observed = new AtomicInteger();
        Effect eff = Signal.effect(() -> observed.set(doubled.get()));
        assertEquals(4, observed.get(), "effect observes derived");
        base.set(5);
        assertEquals(10, observed.get(), "base update propagates through derived");
        eff.dispose();
        assertEquals(0, subscriberCount(doubled), "derived detached after effect dispose");
        assertEquals(0, subscriberCount(base), "parent State has 0 subscribers after effect dispose");

        // {#each} keyed branches reading a Derived also cleanly detach on item removal.
        State<List<String>> items = Signal.state(List.of("A", "B"));
        Derived<Integer> eachDerived = Signal.derived(() -> base.get() + items.get().size());
        Element list = Dom.createElement("ul");
        Dom.root().appendChild(list);
        AnchorNode eachAnchor = Dom.createAnchor();
        list.appendChild(eachAnchor);
        Signal.createRoot(root -> Dom.mountEach(
                list,
                eachAnchor,
                items::get,
                item -> item,
                (p, a, item, index) -> {
                    Element li = Dom.createElement("li");
                    TextNode text = Dom.createText("");
                    li.appendChild(text);
                    Signal.renderEffect(() -> text.setText(item.get() + ":" + eachDerived.get()));
                    p.insertBefore(li, a);
                }
        ));
        Dom.flush();
        assertEquals(1, subscriberCount(base), "base subscribed by each derived");
        items.set(List.of());
        assertEquals(0, subscriberCount(eachDerived), "each derived unsubscribed after all rows removed");
        assertEquals(0, subscriberCount(base), "base has 0 subscribers after each branch disposal");
    }

    private static void testDerivedExceptionCachingAndRecovery() {
        resetRuntime();

        State<Boolean> fail = Signal.state(true);
        State<Integer> source = Signal.state(10);
        AtomicInteger computes = new AtomicInteger();
        Derived<Integer> risky = Signal.derived(() -> {
            computes.incrementAndGet();
            if (fail.get()) {
                throw new IllegalStateException("boom");
            }
            return source.get() * 2;
        });

        IllegalStateException first = assertThrows(IllegalStateException.class, risky::get, "first failure");
        assertEquals("boom", first.getMessage(), "original exception message preserved");
        assertEquals(1, computes.get(), "computed once on first failure");

        IllegalStateException second = assertThrows(IllegalStateException.class, risky::get, "cached failure");
        assertTrue(first == second, "cached exception instance is rethrown consistently");
        assertEquals(1, computes.get(), "cached failure does not recompute or leave computing=true");

        fail.set(false);
        assertEquals(20, risky.get(), "derived recovers after dependency changes");
        assertEquals(2, computes.get(), "recomputed once after recovery");
        assertEquals(20, risky.get(), "subsequent get is clean");
        assertEquals(2, computes.get(), "clean derived does not recompute");

        // A second failure mode: failure left computing=false even when thrown during an effect.
        State<Integer> divisor = Signal.state(0);
        AtomicInteger attempts = new AtomicInteger();
        Derived<Integer> ratio = Signal.derived(() -> {
            attempts.incrementAndGet();
            return 100 / divisor.get();
        });
        assertThrows(ArithmeticException.class, ratio::get, "divide by zero cached");
        assertThrows(ArithmeticException.class, ratio::get, "divide by zero still cached");
        assertEquals(1, attempts.get(), "no recompute while cached arithmetic failure");
        divisor.set(2);
        assertEquals(50, ratio.get(), "recovers from arithmetic exception");
        assertEquals(2, attempts.get(), "retried after divisor update");
    }

    private static void testEffectCleanupSupplierAndOnCleanup() {
        resetRuntime();

        IllegalStateException outside = assertThrows(
                IllegalStateException.class,
                () -> Signal.onCleanup(() -> {}),
                "onCleanup outside owner"
        );
        assertTrue(outside.getMessage().contains("Owner"), "onCleanup error is descriptive: " + outside.getMessage());

        State<Integer> count = Signal.state(0);
        List<String> log = new ArrayList<>();
        AtomicInteger runs = new AtomicInteger();

        // Block lambda returning Runnable selects effect(Supplier<Runnable>).
        Effect eff = Signal.effect(() -> {
            runs.incrementAndGet();
            int v = count.get();
            log.add("run:" + v);
            Signal.onCleanup(() -> log.add("onCleanup:" + v));
            return () -> log.add("returnedCleanup:" + v);
        });

        assertEquals(1, runs.get(), "cleanup effect runs immediately");
        assertEquals(List.of("run:0"), log, "no cleanup before first re-run");

        count.set(1);
        assertEquals(2, runs.get(), "cleanup effect re-runs");
        assertEquals(
                List.of("run:0", "returnedCleanup:0", "onCleanup:0", "run:1"),
                log,
                "both cleanups run before the next re-run (LIFO)"
        );

        eff.dispose();
        assertEquals(
                List.of("run:0", "returnedCleanup:0", "onCleanup:0", "run:1", "returnedCleanup:1", "onCleanup:1"),
                log,
                "cleanups run on dispose"
        );
        count.set(2);
        assertEquals(2, runs.get(), "disposed cleanup effect does not re-run");

        // Plain void block lambda still selects effect(Runnable) unambiguously.
        AtomicInteger plainRuns = new AtomicInteger();
        Effect plain = Signal.effect(() -> plainRuns.incrementAndGet());
        assertEquals(1, plainRuns.get(), "void lambda selects Runnable overload");
        plain.dispose();
    }

    private static void testEffectPhaseOrderingAndDomCommitBeforeUserEffects() {
        RecordingSink sink = resetRuntime();

        State<Integer> count = Signal.state(0);
        TextNode text = Dom.createText("");
        Dom.root().appendChild(text);
        Dom.flush();
        sink.clear();

        List<String> order = new ArrayList<>();

        // Simulates a <script> $effect declared ABOVE markup: its creation ID is lower than
        // render effects, yet RENDER must flush before USER.
        Signal.effect(() -> {
            int c = count.get();
            order.add("user:" + c + ":" + lastSetText(sink));
        });
        Signal.renderEffect(() -> {
            order.add("render:" + count.get());
            text.setText("v" + count.get());
        });
        Dom.flush();
        sink.clear();
        order.clear();

        count.set(1);
        assertEquals(
                List.of("render:1", "user:1:v1"),
                order,
                "RENDER effect queues+commits DOM before USER effect runs"
        );
        List<DecodedCmd> texts = sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT);
        assertTrue(!texts.isEmpty(), "render effect emitted SET_TEXT");
        assertEquals("v1", texts.get(texts.size() - 1).s1(), "latest DOM text is v1");

        // A USER effect writing state that dirties a RENDER effect flushes RENDER before the next USER effect.
        State<Integer> a = Signal.state(0);
        State<Integer> b = Signal.state(0);
        TextNode bText = Dom.createText("");
        Dom.root().appendChild(bText);
        Dom.flush();
        sink.clear();
        List<String> log = new ArrayList<>();

        Signal.effect(() -> {
            int v = a.get();
            if (v > 0) {
                b.set(v * 10);
            }
            log.add("u1:" + v);
        });
        Signal.effect(() -> log.add("u2:" + b.get() + ":" + lastSetText(sink)));
        Signal.renderEffect(() -> bText.setText("b=" + b.get()));
        Dom.flush();
        sink.clear();
        log.clear();

        a.set(1);
        assertEquals(
                List.of("u1:1", "u2:10:b=10"),
                log,
                "user write dirtying render flushes revisit RENDER before continuing USER"
        );
        assertEquals("b=10", lastSetText(sink), "render reset DOM after user write");
    }

    private static void testEffectRootFlushSyncTrackingAndCustomEquality() {
        resetRuntime();

        // effectRoot creates detached scope with explicit disposal handle.
        State<Integer> rootState = Signal.state(0);
        List<Integer> rootSeen = new ArrayList<>();
        Runnable disposeRoot = Signal.effectRoot(dispose -> {
            Signal.effect(() -> rootSeen.add(rootState.get()));
        });
        assertEquals(List.of(0), rootSeen, "effect root initial effect ran");
        rootState.set(1);
        assertEquals(List.of(0, 1), rootSeen, "effect root tracks updates");
        disposeRoot.run();
        rootState.set(2);
        assertEquals(List.of(0, 1), rootSeen, "effect root disposed cleanly");

        // No-arg lambda overload works too.
        AtomicInteger noArgRuns = new AtomicInteger();
        Runnable disposeNoArg = Signal.effectRoot(() -> {
            Signal.effect(() -> {
                rootState.get();
                noArgRuns.incrementAndGet();
            });
        });
        assertEquals(1, noArgRuns.get(), "no-arg effect root ran");
        disposeNoArg.run();
        rootState.set(3);
        assertEquals(1, noArgRuns.get(), "no-arg effect root disposed");

        // flushSync forces pending effects to run inside a batch; flushSync(Runnable) also works.
        State<Integer> syncState = Signal.state(0);
        AtomicInteger syncRuns = new AtomicInteger();
        Signal.effect(() -> {
            syncState.get();
            syncRuns.incrementAndGet();
        });
        assertEquals(1, syncRuns.get(), "flushSync effect initial run");
        Signal.batch(() -> {
            syncState.set(1);
            assertEquals(1, syncRuns.get(), "batched write defers effect");
            Signal.flushSync();
            assertEquals(2, syncRuns.get(), "flushSync forces immediate effect run");
        });
        Signal.batch(() -> {
            Signal.flushSync(() -> syncState.set(2));
            assertEquals(3, syncRuns.get(), "flushSync(Runnable) flushed before returning");
        });

        // tracking() reports whether an observer is actively tracking reads.
        assertTrue(!Signal.tracking(), "outside observers tracking() is false");
        AtomicInteger trackingRuns = new AtomicInteger();
        Effect trackingEff = Signal.effect(() -> {
            assertTrue(Signal.tracking(), "inside effect tracking() is true");
            Signal.untracked(() -> {
                assertTrue(!Signal.tracking(), "inside untracked tracking() is false");
                return null;
            });
            trackingRuns.incrementAndGet();
        });
        assertEquals(1, trackingRuns.get(), "tracking assertions ran");
        trackingEff.dispose();
        assertTrue(!Signal.tracking(), "outside after dispose tracking() is false");

        // Custom equality predicate on state.
        State<String> ci = Signal.state("Alpha", (x, y) -> x == null ? y == null : x.equalsIgnoreCase(y));
        AtomicInteger ciRuns = new AtomicInteger();
        List<String> ciValues = new ArrayList<>();
        Effect ciEff = Signal.effect(() -> {
            ciRuns.incrementAndGet();
            ciValues.add(ci.get());
        });
        assertEquals(1, ciRuns.get(), "custom equality effect initial");
        ci.set("alpha");
        assertEquals(1, ciRuns.get(), "custom equality suppresses equal-ignoring-case update");
        ci.set("Beta");
        assertEquals(2, ciRuns.get(), "custom equality allows non-equal update");
        assertEquals(List.of("Alpha", "Beta"), ciValues, "observed custom equality values");
        ciEff.dispose();
    }

    private static void testUiThreadConfinementAndEventDispatchUntracked() {
        RecordingSink sink = resetRuntime();

        Signal.bindUiThread();
        State<Integer> uiState = Signal.state(0);
        Element uiEl = Dom.createElement("div");
        TextNode uiText = Dom.createText("ui");
        uiEl.appendChild(uiText);

        List<String> bgErrors = new ArrayList<>();
        Thread bg = new Thread(() -> {
            captureError(bgErrors, "state.set", () -> uiState.set(1));
            captureError(bgErrors, "effect", () -> Signal.effect(() -> {}));
            captureError(bgErrors, "text.setText", () -> uiText.setText("bg"));
            captureError(bgErrors, "createElement", () -> Dom.createElement("span"));
        }, "jui-bg-test");
        bg.start();
        try {
            bg.join(5000);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new AssertionError("interrupted joining background thread", e);
        }
        assertTrue(!bg.isAlive(), "background thread finished");
        assertEquals(4, bgErrors.size(), "all 4 background mutations rejected: " + bgErrors);
        assertTrue(
                bgErrors.stream().allMatch(m -> m.contains("App.dispatch(...)")),
                "errors point to App.dispatch(...): " + bgErrors
        );
        assertEquals(0, uiState.get(), "background state mutation did not apply");

        // resetForTesting clears UI-thread confinement so unbound threads are allowed.
        resetRuntime();
        State<Integer> unbound = Signal.state(0);
        Thread bgAllowed = new Thread(() -> unbound.set(7), "jui-bg-unbound");
        bgAllowed.start();
        try {
            bgAllowed.join(5000);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new AssertionError("interrupted joining unbound background thread", e);
        }
        assertEquals(7, unbound.get(), "unbound background writes allowed");

        // EventRegistry.dispatch executes handlers inside batch + untracked.
        RecordingSink dispatchSink = resetRuntime();
        State<Integer> trigger = Signal.state(0);
        State<Integer> handlerRead = Signal.state(0);
        AtomicInteger handlerValues = new AtomicInteger(-1);
        Element btn = Dom.createElement("button");
        Dom.root().appendChild(btn);
        int cb = EventRegistry.registerClick(() -> handlerValues.set(handlerRead.get()));
        AtomicInteger effectRuns = new AtomicInteger();
        Effect eff = Signal.effect(() -> {
            effectRuns.incrementAndGet();
            trigger.get();
            EventRegistry.dispatch(cb, EventRegistry.EVENT_CLICK, "");
        });
        Dom.flush();
        assertEquals(1, effectRuns.get(), "dispatch effect ran once");
        assertEquals(0, handlerValues.get(), "handler executed inside dispatch");
        handlerRead.set(99);
        assertEquals(1, effectRuns.get(), "handler read was untracked and did not subscribe enclosing effect");
        assertEquals(0, handlerValues.get(), "handler not re-run by untracked state change");
        trigger.set(1);
        assertEquals(2, effectRuns.get(), "tracked trigger still re-runs effect");
        assertEquals(99, handlerValues.get(), "handler sees updated untracked state on next dispatch");
        eff.dispose();
        assertEquals(0, subscriberCount(trigger), "disposed dispatch effect detached from trigger");
    }

    private static void testEffectDynamicDepsCleanupAndDispose() {
        resetRuntime();

        State<Boolean> useA = Signal.state(true);
        State<String> a = Signal.state("A1");
        State<String> b = Signal.state("B1");

        List<String> log = new ArrayList<>();
        AtomicInteger cleanups = new AtomicInteger();

        Effect eff = Signal.effect(() -> {
            Owner current = Signal.currentOwner();
            if (current != null) {
                current.onCleanup(cleanups::incrementAndGet);
            }
            log.add(useA.get() ? a.get() : b.get());
        });

        assertEquals(List.of("A1"), log, "initial branch A");
        assertEquals(0, cleanups.get(), "no cleanup yet");

        // Changing b while on branch A should NOT trigger effect
        b.set("B2");
        assertEquals(List.of("A1"), log, "b is not tracked on branch A");

        // Switch to branch B -> cleanup runs, tracks b, drops a
        useA.set(false);
        assertEquals(List.of("A1", "B2"), log, "switched to branch B");
        assertEquals(1, cleanups.get(), "previous run cleanup invoked");

        // Changing a now MUST NOT trigger effect!
        a.set("A2");
        assertEquals(List.of("A1", "B2"), log, "old dependency a was unsubscribed");

        // Changing b DOES trigger effect
        b.set("B3");
        assertEquals(List.of("A1", "B2", "B3"), log, "b is tracked");
        assertEquals(2, cleanups.get(), "cleanup before each re-run");

        // Dispose stops further runs and triggers final cleanup
        eff.dispose();
        assertEquals(3, cleanups.get(), "cleanup invoked on dispose");
        b.set("B4");
        assertEquals(List.of("A1", "B2", "B3"), log, "disposed effect does not run");
    }

    private static void testBatchCoalescingAndSingleDomFlush() {
        RecordingSink sink = resetRuntime();

        State<Integer> x = Signal.state(1);
        State<Integer> y = Signal.state(2);
        TextNode text = Dom.createText("");
        Dom.root().appendChild(text);

        AtomicInteger runs = new AtomicInteger();
        Signal.effect(() -> {
            runs.incrementAndGet();
            text.setText(x.get() + "+" + y.get() + "=" + (x.get() + y.get()));
        });
        Dom.flush();
        sink.clear();
        assertEquals(1, runs.get(), "initial run");

        // Multiple writes in nested batch -> 1 effect run + 1 Dom.flush()!
        Signal.batch(() -> {
            x.set(10);
            Signal.batch(() -> {
                y.set(20);
                x.set(100);
            });
            y.set(200);
        });

        assertEquals(2, runs.get(), "batched writes trigger exactly ONE effect re-run");
        assertEquals(1, sink.flushCount(), "batched writes trigger exactly ONE Dom.flush()");
        List<DecodedCmd> cmds = sink.allCommands();
        assertEquals(1, cmds.size(), "exactly one SET_TEXT command");
        assertEquals(CommandBuffer.OP_SET_TEXT, cmds.get(0).opcode(), "opcode SET_TEXT");
        assertEquals("100+200=300", cmds.get(0).s1(), "final coalesced text");
    }

    private static void testOwnerHierarchyAndUntracked() {
        resetRuntime();

        State<Integer> s = Signal.state(0);
        State<Integer> ignored = Signal.state(100);
        List<String> events = new ArrayList<>();

        Owner root = Signal.createRoot(r -> {
            r.onCleanup(() -> events.add("root-cleanup"));
            Owner child = Signal.createChildOwner();
            child.onCleanup(() -> events.add("child-cleanup"));
            child.runWith(() -> {
                Signal.effect(() -> {
                    int v = s.get();
                    int u = Signal.untracked(ignored::get);
                    events.add("eff:" + v + ":" + u);
                });
            });
        });

        assertEquals(List.of("eff:0:100"), events, "initial effect inside child owner");

        // Changing untracked signal does NOT trigger effect
        ignored.set(200);
        assertEquals(List.of("eff:0:100"), events, "untracked read did not subscribe");

        s.set(1);
        assertEquals(List.of("eff:0:100", "eff:1:200"), events, "tracked write triggers effect");

        // Disposing root disposes child first (LIFO) + stops nested effect
        root.dispose();
        assertTrue(root.isDisposed(), "root disposed");
        assertEquals(
                List.of("eff:0:100", "eff:1:200", "child-cleanup", "root-cleanup"),
                events,
                "hierarchical LIFO cleanup order"
        );

        s.set(2);
        assertEquals(4, events.size(), "nested effect stopped after root disposal");
    }

    private static void testContextApiOwnerIsolationAndLazyAllocation() {
        resetRuntime();

        ContextKey<String> themeKey = Context.create("theme");
        ContextKey<String> localKey = Context.create("local");
        ContextKey<Integer> countKey = Context.create();

        IllegalStateException setOutside = assertThrows(
                IllegalStateException.class,
                () -> Context.set(themeKey, "dark"),
                "Context.set outside owner"
        );
        assertTrue(setOutside.getMessage().contains("Owner"), "Context.set error is descriptive: " + setOutside.getMessage());

        IllegalStateException getOutside = assertThrows(
                IllegalStateException.class,
                () -> Context.get(themeKey),
                "Context.get outside owner"
        );
        assertTrue(getOutside.getMessage().contains("Owner"), "Context.get error is descriptive: " + getOutside.getMessage());
        assertTrue(Context.find(themeKey).isEmpty(), "Context.find outside owner is empty");
        assertTrue(!Context.has(themeKey), "Context.has outside owner is false");

        // Owner context map is lazily allocated (null until Context.set).
        Owner unconfigured = Signal.createChildOwner();
        assertTrue(readField(unconfigured, "context") == null, "context map lazily null before set");
        unconfigured.runWith(() -> Context.set(localKey, "provided"));
        assertTrue(readField(unconfigured, "context") != null, "context map allocated on set");

        List<String> observations = new ArrayList<>();
        Signal.createRoot(rootOwner -> rootOwner.runWith(() -> {
            Context.set(themeKey, "dark");
            Context.set(countKey, 7);

            Owner siblingA = Signal.createChildOwner();
            Owner siblingB = Signal.createChildOwner();

            siblingA.runWith(() -> {
                Context.set(localKey, "from-A");
                Owner grandchild = Signal.createChildOwner();
                grandchild.runWith(() -> {
                    observations.add(Context.get(themeKey) + ":" + Context.get(countKey));
                    observations.add(Context.get(localKey));
                    observations.add(String.valueOf(Context.find(localKey).isPresent()));
                    observations.add(String.valueOf(Context.has(themeKey)));
                });
            });

            siblingB.runWith(() -> {
                observations.add("B:" + Context.get(themeKey));
                observations.add("B-has-local:" + Context.has(localKey));
                observations.add("B-find-local:" + Context.find(localKey).isEmpty());
                IllegalStateException missing = assertThrows(
                        IllegalStateException.class,
                        () -> Context.get(localKey),
                        "sibling B must not see sibling A context"
                );
                assertTrue(missing.getMessage().contains("local"), "missing context error names key: " + missing.getMessage());
            });
        }));

        assertEquals(
                List.of("dark:7", "from-A", "true", "true", "B:dark", "B-has-local:false", "B-find-local:true"),
                observations,
                "ancestor context resolves through parent chain; siblings stay isolated"
        );
    }

    private static void testLifecycleOnMountOnDestroyMountHandleAndBranchCleanup() {
        RecordingSink sink = resetRuntime();

        // Lifecycle hooks require an active owner.
        assertThrows(
                IllegalStateException.class,
                () -> Lifecycle.onMount(() -> {}),
                "onMount outside owner"
        );
        assertThrows(
                IllegalStateException.class,
                () -> Lifecycle.onDestroy(() -> {}),
                "onDestroy outside owner"
        );

        State<Integer> value = Signal.state(0);
        List<String> log = new ArrayList<>();
        List<Integer> onMountSeen = new ArrayList<>();

        MountHandle handle = Dom.mountTracked(Dom.root(), null, (parent, anchor) -> {
            log.add("mount-body");
            Element card = Dom.createElement("div");
            parent.insertBefore(card, anchor);
            TextNode text = Dom.createText("");
            card.appendChild(text);
            Signal.renderEffect(() -> text.setText("v" + value.get()));

            Effect mountEffect = Lifecycle.onMount(() -> {
                log.add("onMount");
                assertTrue(!sink.allCommands().isEmpty(), "initial DOM commands committed before onMount");
                onMountSeen.add(value.get());
                return () -> log.add("onMount-cleanup");
            });
            assertEquals(EffectPhase.USER, mountEffect.phase(), "onMount registers USER phase effect");
            Lifecycle.onDestroy(() -> log.add("onDestroy"));

            // Plain void block lambda selects onMount(Runnable) overload.
            Lifecycle.onMount(() -> log.add("onMount-runnable"));
        });

        assertEquals(List.of("mount-body", "onMount", "onMount-runnable"), log,
                "onMount runs after mount body and after initial DOM commit");
        assertTrue(!sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT).isEmpty(), "initial render effect emitted text");

        sink.clear();
        value.set(1);
        assertEquals(1, onMountSeen.size(), "untracked onMount body did not subscribe to reactive state");
        assertEquals("v1", lastSetText(sink), "render effect tracked state normally");
        assertEquals(3, log.size(), "changing state did not re-run onMount");

        // MountHandle.unmount() disposes effects, runs onDestroy + returned cleanup, removes DOM.
        sink.clear();
        handle.unmount();
        Dom.flush();
        assertEquals(
                List.of("mount-body", "onMount", "onMount-runnable", "onMount-cleanup", "onDestroy"),
                log,
                "onMount returned cleanup + onDestroy run on unmount"
        );
        assertTrue(!sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).isEmpty(),
                "unmount removed tracked DOM nodes");

        // Branch unmount ({#if}) disposes branch owner and runs onMount cleanup + onDestroy.
        RecordingSink sink2 = resetRuntime();
        State<Boolean> show = Signal.state(true);
        List<String> branchLog = new ArrayList<>();
        Owner branchRoot = Signal.createRoot(root -> {
            Dom.mountIf(
                    Dom.root(),
                    null,
                    show::get,
                    (p, a) -> {
                        Element row = Dom.createElement("p");
                        p.insertBefore(row, a);
                        Lifecycle.onMount(() -> {
                            branchLog.add("branch-mount");
                            return () -> branchLog.add("branch-cleanup");
                        });
                        Lifecycle.onDestroy(() -> branchLog.add("branch-destroy"));
                    },
                    null
            );
        });
        Signal.flushPendingEffects();
        Dom.flush();
        assertEquals(List.of("branch-mount"), branchLog, "branch onMount ran once after mount commits");

        sink2.clear();
        show.set(false);
        Dom.flush();
        assertEquals(
                List.of("branch-mount", "branch-cleanup", "branch-destroy"),
                branchLog,
                "branch unmount runs onMount cleanup and onDestroy"
        );
        assertTrue(!sink2.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).isEmpty(),
                "branch DOM removed on unmount");
        branchRoot.dispose();
    }

    private static void testReactiveListFineGrained() {
        resetRuntime();

        ReactiveList<String> list = new ReactiveList<>();
        AtomicInteger sizeRuns = new AtomicInteger();
        AtomicInteger versionRuns = new AtomicInteger();
        AtomicInteger listRuns = new AtomicInteger();

        Signal.effect(() -> {
            list.size();
            sizeRuns.incrementAndGet();
        });
        Signal.effect(() -> {
            list.contains("missing");
            versionRuns.incrementAndGet();
        });
        Signal.effect(() -> {
            list.isEmpty();
            listRuns.incrementAndGet();
        });

        assertEquals(1, sizeRuns.get(), "size effect initial");
        assertEquals(1, versionRuns.get(), "version effect initial");
        assertEquals(1, listRuns.get(), "list effect initial");

        list.add("a");
        assertEquals(2, sizeRuns.get(), "add invalidates size effect");
        assertEquals(2, versionRuns.get(), "add invalidates version effect");
        assertEquals(2, listRuns.get(), "add invalidates isEmpty effect");
        assertEquals(List.of("a"), list, "list content");

        // set does NOT change length: version invalidated, size effect NOT invalidated.
        list.set(0, "b");
        assertEquals(2, sizeRuns.get(), "set does not invalidate size effect");
        assertEquals(3, versionRuns.get(), "set invalidates version effect");
        assertEquals(2, listRuns.get(), "set does not invalidate isEmpty effect");

        Derived<Boolean> empty = Signal.derived(list::isEmpty);
        assertEquals(false, empty.get(), "derived sees non-empty list");

        AtomicInteger eachRuns = new AtomicInteger();
        List<String> seen = new ArrayList<>();
        Signal.effect(() -> {
            eachRuns.incrementAndGet();
            seen.clear();
            for (String s : list) {
                seen.add(s);
            }
        });
        assertEquals(List.of("b"), seen, "iteration initial content");
        int runsBefore = eachRuns.get();

        // Mutate inside a batch: add + removeIf coalesce into one effect run.
        list.add("c");
        list.add("d");
        list.removeIf(s -> s.equals("c"));
        assertTrue(eachRuns.get() > runsBefore, "list mutations invalidate iterator effect");

        Signal.batch(() -> {
            list.add("e");
            list.replaceAll(s -> s.toUpperCase());
            list.sort(null);
        });
        assertTrue(list.contains("E"), "replaceAll/sort applied");
        int snapshotRuns = eachRuns.get();
        Signal.batch(() -> {
            list.add("x");
            list.remove("x");
        });
        assertEquals(snapshotRuns + 1, eachRuns.get(), "batched mutations trigger exactly one effect run");

        list.clear();
        assertEquals(true, empty.get(), "derived isEmpty becomes true after clear");
        assertTrue(list.isEmpty(), "list cleared");
    }

    private static void testReactiveMapFineGrainedAndNoMissingKeyAllocation() {
        resetRuntime();

        ReactiveMap<String, Integer> map = new ReactiveMap<>();

        // Reading 10,000 missing keys must allocate ZERO per-key signals.
        for (int i = 0; i < 10_000; i++) {
            assertEquals(null, map.get("missing-" + i), "missing key returns null");
            assertTrue(!map.containsKey("missing-" + i), "missing key containsKey false");
        }
        assertEquals(0, mapSizeField(map, "keySignals"), "missing-key reads allocate zero per-key signals");

        map.put("a", 1);
        map.put("b", 2);
        assertEquals(2, mapSizeField(map, "keySignals"), "one per-key signal per existing key");

        AtomicInteger aRuns = new AtomicInteger();
        AtomicInteger bRuns = new AtomicInteger();
        AtomicInteger iterRuns = new AtomicInteger();
        List<Integer> seen = new ArrayList<>();

        Signal.effect(() -> {
            aRuns.incrementAndGet();
            map.get("a");
        });
        Signal.effect(() -> {
            bRuns.incrementAndGet();
            map.get("b");
        });
        Signal.effect(() -> {
            iterRuns.incrementAndGet();
            seen.clear();
            for (Map.Entry<String, Integer> e : map.entrySet()) {
                seen.add(e.getValue());
            }
        });

        assertEquals(1, aRuns.get(), "a effect initial");
        assertEquals(1, bRuns.get(), "b effect initial");
        assertEquals(1, iterRuns.get(), "iteration effect initial");

        // Updating "a" invalidates only observers reading "a" (plus coarse iteration), NOT "b".
        map.put("a", 10);
        assertEquals(2, aRuns.get(), "put(a) invalidates observer reading a");
        assertEquals(1, bRuns.get(), "put(a) does NOT invalidate observer reading b");
        assertEquals(2, iterRuns.get(), "put(a) invalidates coarse iteration observer");
        assertTrue(seen.contains(10) && seen.contains(2), "iteration sees updated value");

        // Removing an existing key notifies its key observer via per-key signal.
        map.remove("b");
        assertEquals(2, aRuns.get(), "remove(b) does NOT invalidate observer reading a");
        assertEquals(2, bRuns.get(), "remove(b) invalidates observer reading b");
        assertEquals(3, iterRuns.get(), "remove(b) invalidates iteration");
        assertEquals(1, mapSizeField(map, "keySignals"), "removed key signal cleaned up");

        // Re-adding a previously removed key notifies observers whose missing read tracked version.
        map.put("b", 20);
        assertEquals(3, bRuns.get(), "re-add(b) invalidates missing-key observer");
        assertEquals(2, mapSizeField(map, "keySignals"), "re-added key gets fresh signal");

        assertTrue(map.containsKey("a"), "containsKey existing tracks per-key signal");
        map.clear();
        assertTrue(map.isEmpty(), "map cleared");
        assertEquals(0, mapSizeField(map, "keySignals"), "clear removes all key signals");
        assertEquals(3, aRuns.get(), "clear invalidates observer reading a");
    }

    private static void testReactiveSetFineGrainedAndNoMissingKeyAllocation() {
        resetRuntime();

        ReactiveSet<String> set = new ReactiveSet<>();
        for (int i = 0; i < 10_000; i++) {
            assertTrue(!set.contains("missing-" + i), "missing element contains false");
        }
        assertEquals(0, mapSizeField(set, "presence"), "missing-element checks allocate zero per-element signals");

        set.add("a");
        set.add("b");
        assertEquals(2, mapSizeField(set, "presence"), "presence signal per existing element");

        AtomicInteger aRuns = new AtomicInteger();
        AtomicInteger bRuns = new AtomicInteger();
        AtomicInteger sizeRuns = new AtomicInteger();
        Signal.effect(() -> {
            aRuns.incrementAndGet();
            set.contains("a");
        });
        Signal.effect(() -> {
            bRuns.incrementAndGet();
            set.contains("b");
        });
        Signal.effect(() -> {
            sizeRuns.incrementAndGet();
            set.size();
        });

        assertEquals(1, aRuns.get(), "set a effect initial");
        assertEquals(1, bRuns.get(), "set b effect initial");
        assertEquals(1, sizeRuns.get(), "set size effect initial");

        set.add("c");
        assertEquals(1, aRuns.get(), "adding c does not invalidate existing a observer");
        assertEquals(1, bRuns.get(), "adding c does not invalidate existing b observer");
        assertEquals(2, sizeRuns.get(), "adding c invalidates size observer");

        set.remove("a");
        assertEquals(2, aRuns.get(), "removing a invalidates a observer");
        assertEquals(1, bRuns.get(), "removing a does not invalidate b observer");
        assertEquals(3, sizeRuns.get(), "removing a invalidates size observer");
        assertEquals(2, mapSizeField(set, "presence"), "removed element presence cleared");

        set.addAll(List.of("a", "d"));
        assertEquals(3, aRuns.get(), "re-adding a invalidates observer");
        assertTrue(set.containsAll(List.of("a", "b", "c", "d")), "addAll applied");
        set.removeIf(s -> s.startsWith("c") || s.startsWith("d"));
        assertTrue(!set.contains("c") && !set.contains("d"), "removeIf applied");
        set.clear();
        assertTrue(set.isEmpty(), "set cleared");
        assertEquals(0, mapSizeField(set, "presence"), "clear removes all presence signals");
    }

    private static Object readField(Object target, String fieldName) {
        try {
            java.lang.reflect.Field field = target.getClass().getDeclaredField(fieldName);
            field.setAccessible(true);
            return field.get(target);
        } catch (ReflectiveOperationException e) {
            throw new AssertionError("failed reading field " + fieldName, e);
        }
    }

    private static int mapSizeField(Object target, String fieldName) {
        Object map = readField(target, fieldName);
        return ((Map<?, ?>) map).size();
    }

    // =========================================================================
    // 2. CommandBuffer Exact Binary Layout Tests (0x01..0x0F)
    // =========================================================================

    private static void testCommandBufferExactByteLayoutAllOpcodes() {
        CommandBuffer cb = new CommandBuffer();

        // 0x01 CREATE_ELEMENT: node_id=0x04030201, tag="div" (len=3)
        cb.createElement(0x04030201, "div");
        assertBytesEquals(
                new byte[] {
                        0x01,
                        0x01, 0x02, 0x03, 0x04, // u32 LE node_id
                        0x03, 0x00,             // u16 LE tag_len
                        'd', 'i', 'v'           // UTF-8
                },
                cb.toByteArray(),
                "0x01 CREATE_ELEMENT"
        );
        cb.clear();

        // 0x02 CREATE_TEXT: node_id=2, text="hi—é" (UTF-8: 68 69 e2 80 94 c3 a9 = 7 bytes)
        String utf8Text = "hi—é";
        byte[] utf8TextBytes = utf8Text.getBytes(StandardCharsets.UTF_8);
        assertEquals(7, utf8TextBytes.length, "UTF-8 byte length check");
        cb.createText(2, utf8Text);
        assertBytesEquals(
                concat(new byte[] { 0x02, 0x02, 0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00 }, utf8TextBytes),
                cb.toByteArray(),
                "0x02 CREATE_TEXT"
        );
        cb.clear();

        // 0x03 REMOVE_NODE: node_id=0x0000012C (300)
        cb.removeNode(300);
        assertBytesEquals(
                new byte[] { 0x03, 0x2C, 0x01, 0x00, 0x00 },
                cb.toByteArray(),
                "0x03 REMOVE_NODE"
        );
        cb.clear();

        // 0x04 APPEND_CHILD: parent=0, child=5
        cb.appendChild(0, 5);
        assertBytesEquals(
                new byte[] { 0x04, 0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00 },
                cb.toByteArray(),
                "0x04 APPEND_CHILD"
        );
        cb.clear();

        // 0x05 INSERT_BEFORE: parent=1, child=7, anchor=0
        cb.insertBefore(1, 7, 0);
        assertBytesEquals(
                new byte[] { 0x05, 0x01, 0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00 },
                cb.toByteArray(),
                "0x05 INSERT_BEFORE"
        );
        cb.clear();

        // 0x06 SET_TEXT: node_id=9, text="ok"
        cb.setText(9, "ok");
        assertBytesEquals(
                new byte[] { 0x06, 0x09, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 'o', 'k' },
                cb.toByteArray(),
                "0x06 SET_TEXT"
        );
        cb.clear();

        // 0x07 SET_CLASS: node_id=10, class="a b"
        cb.setClass(10, "a b");
        assertBytesEquals(
                new byte[] { 0x07, 0x0A, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 'a', ' ', 'b' },
                cb.toByteArray(),
                "0x07 SET_CLASS"
        );
        cb.clear();

        // 0x08 SET_ATTR: node_id=11, key="id" (u16), val="x" (u32)
        cb.setAttr(11, "id", "x");
        assertBytesEquals(
                new byte[] {
                        0x08,
                        0x0B, 0x00, 0x00, 0x00, // node_id
                        0x02, 0x00,             // key_len u16
                        'i', 'd',
                        0x01, 0x00, 0x00, 0x00, // val_len u32
                        'x'
                },
                cb.toByteArray(),
                "0x08 SET_ATTR"
        );
        cb.clear();

        // 0x09 REGISTER_EVENT: node_id=12, event_type=2 (INPUT), callback_id=0x00010002
        cb.registerEvent(12, EventRegistry.EVENT_INPUT, 0x00010002);
        assertBytesEquals(
                new byte[] {
                        0x09,
                        0x0C, 0x00, 0x00, 0x00, // node_id
                        0x02,                   // event_type u8
                        0x02, 0x00, 0x01, 0x00  // callback_id u32 LE
                },
                cb.toByteArray(),
                "0x09 REGISTER_EVENT"
        );
        cb.clear();

        // 0x0A UNREGISTER_EVENT: node_id=12, event_type=3 (KEYDOWN)
        cb.unregisterEvent(12, EventRegistry.EVENT_KEYDOWN);
        assertBytesEquals(
                new byte[] {
                        0x0A,
                        0x0C, 0x00, 0x00, 0x00,
                        0x03
                },
                cb.toByteArray(),
                "0x0A UNREGISTER_EVENT"
        );
        cb.clear();

        // 0x0B REGISTER_CSS_RULE: selector=".btn" (u16), props="color:red;" (u32)
        cb.registerCssRule(".btn", "color:red;");
        assertBytesEquals(
                concat(
                        new byte[] { 0x0B, 0x04, 0x00, '.', 'b', 't', 'n', 0x0A, 0x00, 0x00, 0x00 },
                        "color:red;".getBytes(StandardCharsets.UTF_8)
                ),
                cb.toByteArray(),
                "0x0B REGISTER_CSS_RULE"
        );
        cb.clear();

        // 0x0C CREATE_ANCHOR: node_id=13
        cb.createAnchor(13);
        assertBytesEquals(
                new byte[] { 0x0C, 0x0D, 0x00, 0x00, 0x00 },
                cb.toByteArray(),
                "0x0C CREATE_ANCHOR"
        );
        cb.clear();

        // 0x0D REMOVE_ATTR: node_id=11, key="title" (u16)
        cb.removeAttr(11, "title");
        assertBytesEquals(
                new byte[] {
                        0x0D,
                        0x0B, 0x00, 0x00, 0x00,
                        0x05, 0x00,
                        't', 'i', 't', 'l', 'e'
                },
                cb.toByteArray(),
                "0x0D REMOVE_ATTR"
        );
        cb.clear();

        // 0x0E CLEAR_CHILDREN: parent_id=1
        cb.clearChildren(1);
        assertBytesEquals(
                new byte[] { 0x0E, 0x01, 0x00, 0x00, 0x00 },
                cb.toByteArray(),
                "0x0E CLEAR_CHILDREN"
        );
        cb.clear();

        // 0x0F CLEAR_CSS_RULES: no payload
        cb.clearCssRules();
        assertBytesEquals(
                new byte[] { 0x0F },
                cb.toByteArray(),
                "0x0F CLEAR_CSS_RULES"
        );

        // flushTo clears buffer and is a no-op when empty
        AtomicInteger flushes = new AtomicInteger();
        cb.flushTo((bytes, len) -> {
            flushes.incrementAndGet();
            assertEquals(bytes.length, len, "flush length matches");
        });
        assertEquals(1, flushes.get(), "flushed once");
        assertTrue(cb.isEmpty(), "buffer cleared after flush");
        cb.flushTo((bytes, len) -> flushes.incrementAndGet());
        assertEquals(1, flushes.get(), "empty flushTo is a no-op");
    }

    // =========================================================================
    // 3. DOM & EventRegistry Tests
    // =========================================================================

    private static void testEventsAndSubtreeCleanup() {
        RecordingSink sink = resetRuntime();

        assertEquals(0, Dom.root().id(), "virtual root id is 0");
        Element container = Dom.createElement("div");
        Element btn = Dom.createElement("button");
        Element input = Dom.createElement("input");
        container.appendChild(btn).appendChild(input);
        Dom.root().appendChild(container);

        List<String> events = new ArrayList<>();
        btn.onClick(() -> events.add("click"));
        input.onInput(e -> events.add("input:" + e.value()));
        input.onKeyDown(e -> events.add("key:" + e.key()));
        Dom.flush();

        assertEquals(3, EventRegistry.registeredCount(), "3 handlers registered");

        List<DecodedCmd> regCmds = sink.commandsOfOpcode(CommandBuffer.OP_REGISTER_EVENT);
        assertEquals(3, regCmds.size(), "3 REGISTER_EVENT commands");
        int clickCb = regCmds.get(0).a3();
        int inputCb = regCmds.get(1).a3();
        int keyCb = regCmds.get(2).a3();

        EventRegistry.dispatch(clickCb, EventRegistry.EVENT_CLICK, "");
        EventRegistry.dispatch(inputCb, EventRegistry.EVENT_INPUT, "hello café");
        EventRegistry.dispatch(keyCb, EventRegistry.EVENT_KEYDOWN, "enter");
        assertEquals(List.of("click", "input:hello café", "key:enter"), events, "all 3 event types dispatched");

        // Unregister click explicitly
        sink.clear();
        btn.onClick(null);
        Dom.flush();
        assertEquals(2, EventRegistry.registeredCount(), "click handler unregistered");
        List<DecodedCmd> unregCmds = sink.commandsOfOpcode(CommandBuffer.OP_UNREGISTER_EVENT);
        assertEquals(1, unregCmds.size(), "UNREGISTER_EVENT emitted");
        assertEquals(btn.id(), unregCmds.get(0).a1(), "unregistered node id");

        // Removing parent container cleans up all remaining descendant handlers!
        sink.clear();
        container.remove();
        Dom.flush();
        assertEquals(0, EventRegistry.registeredCount(), "subtree handlers cleaned up on remove()");
        List<DecodedCmd> removeCmds = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE);
        assertEquals(1, removeCmds.size(), "single REMOVE_NODE for container");
        assertEquals(container.id(), removeCmds.get(0).a1(), "removed container id");

        // Calling remove() twice is idempotent
        sink.clear();
        container.remove();
        Dom.flush();
        assertEquals(0, sink.allCommands().size(), "double remove is no-op");
    }

    private static void testFocusBlurKeyUpEventsAndKeyEventModifiers() {
        RecordingSink sink = resetRuntime();

        assertEquals(1, (int) EventRegistry.EVENT_CLICK, "EVENT_CLICK constant");
        assertEquals(2, (int) EventRegistry.EVENT_INPUT, "EVENT_INPUT constant");
        assertEquals(3, (int) EventRegistry.EVENT_KEYDOWN, "EVENT_KEYDOWN constant");
        assertEquals(4, (int) EventRegistry.EVENT_FOCUS, "EVENT_FOCUS constant");
        assertEquals(5, (int) EventRegistry.EVENT_BLUR, "EVENT_BLUR constant");
        assertEquals(6, (int) EventRegistry.EVENT_KEYUP, "EVENT_KEYUP constant");

        // Backward-compatible KeyEvent constructor and enriched modifier constructor.
        KeyEvent plain = new KeyEvent("Enter");
        assertEquals("Enter", plain.key(), "plain KeyEvent key");
        assertEquals(false, plain.ctrl(), "plain ctrl false");
        assertEquals(false, plain.shift(), "plain shift false");
        assertEquals(false, plain.alt(), "plain alt false");
        assertEquals(false, plain.meta(), "plain meta false");
        assertEquals(false, plain.control(), "control alias matches ctrl");

        KeyEvent mods = new KeyEvent("k", true, false, true, true);
        assertEquals("k", mods.key(), "modifier KeyEvent key");
        assertEquals(true, mods.ctrl(), "ctrl true");
        assertEquals(false, mods.shift(), "shift false");
        assertEquals(true, mods.alt(), "alt true");
        assertEquals(true, mods.meta(), "meta true");

        // Legacy plain payload parsing.
        KeyEvent parsedPlain = KeyEvent.fromPayload("Escape");
        assertEquals("Escape", parsedPlain.key(), "legacy plain payload key");
        assertEquals(false, parsedPlain.ctrl(), "legacy plain payload has no modifiers");

        // Structured payload parsing (both 0/1 and true/false tokens).
        KeyEvent parsedStructured = KeyEvent.fromPayload("k|1|0|1|1");
        assertEquals("k", parsedStructured.key(), "structured key");
        assertEquals(true, parsedStructured.ctrl(), "structured ctrl");
        assertEquals(false, parsedStructured.shift(), "structured shift");
        assertEquals(true, parsedStructured.alt(), "structured alt");
        assertEquals(true, parsedStructured.meta(), "structured meta");
        KeyEvent parsedWords = KeyEvent.fromPayload("tab|false|true|false|false");
        assertEquals("tab", parsedWords.key(), "word token key");
        assertEquals(true, parsedWords.shift(), "word token shift");

        Element container = Dom.createElement("div");
        Element button = Dom.createElement("button");
        Element input = Dom.createElement("input");
        container.appendChild(button).appendChild(input);
        Dom.root().appendChild(container);

        List<String> events = new ArrayList<>();
        List<KeyEvent> keyUps = new ArrayList<>();
        List<KeyEvent> keyDowns = new ArrayList<>();
        button.onFocus(() -> events.add("focus:button"));
        button.onBlur(() -> events.add("blur:button"));
        input.onKeyUp(e -> {
            keyUps.add(e);
            events.add("keyup:" + e.key());
        });
        input.onKeyDown(e -> keyDowns.add(e));
        Dom.flush();

        assertEquals(4, EventRegistry.registeredCount(), "4 handlers registered");

        Map<String, Integer> cbByEvent = new HashMap<>();
        for (DecodedCmd cmd : sink.commandsOfOpcode(CommandBuffer.OP_REGISTER_EVENT)) {
            int nodeId = cmd.a1();
            int type = cmd.a2();
            int cbId = cmd.a3();
            cbByEvent.put(type + ":" + nodeId, cbId);
        }
        int focusCb = cbByEvent.get((int) EventRegistry.EVENT_FOCUS + ":" + button.id());
        int blurCb = cbByEvent.get((int) EventRegistry.EVENT_BLUR + ":" + button.id());
        int keyUpCb = cbByEvent.get((int) EventRegistry.EVENT_KEYUP + ":" + input.id());
        int keyDownCb = cbByEvent.get((int) EventRegistry.EVENT_KEYDOWN + ":" + input.id());
        assertEquals(true, focusCb > 0, "FOCUS registration emitted");
        assertEquals(true, blurCb > 0, "BLUR registration emitted");
        assertEquals(true, keyUpCb > 0, "KEYUP registration emitted");
        assertEquals(true, keyDownCb > 0, "KEYDOWN registration emitted");

        EventRegistry.dispatch(focusCb, EventRegistry.EVENT_FOCUS, "");
        EventRegistry.dispatch(blurCb, EventRegistry.EVENT_BLUR, "");
        EventRegistry.dispatch(keyUpCb, EventRegistry.EVENT_KEYUP, "k|1|0|0|1");
        EventRegistry.dispatch(keyDownCb, EventRegistry.EVENT_KEYDOWN, "enter");

        assertEquals(List.of("focus:button", "blur:button", "keyup:k"), events, "focus/blur/keyup dispatched");
        assertEquals(1, keyUps.size(), "one keyup delivered");
        assertEquals("k", keyUps.get(0).key(), "keyup key");
        assertEquals(true, keyUps.get(0).ctrl(), "keyup ctrl modifier");
        assertEquals(false, keyUps.get(0).shift(), "keyup shift modifier");
        assertEquals(false, keyUps.get(0).alt(), "keyup alt modifier");
        assertEquals(true, keyUps.get(0).meta(), "keyup meta modifier");
        assertEquals(1, keyDowns.size(), "one keydown delivered");
        assertEquals("enter", keyDowns.get(0).key(), "legacy plain keydown payload");
        assertEquals(false, keyDowns.get(0).ctrl(), "legacy plain keydown modifiers false");

        // Unregister individual focus/blur/keyup handlers and cleanup subtree.
        sink.clear();
        button.onFocus(null);
        button.onBlur(null);
        input.onKeyUp(null);
        Dom.flush();
        assertEquals(1, EventRegistry.registeredCount(), "only keydown handler remains");
        assertEquals(3, sink.commandsOfOpcode(CommandBuffer.OP_UNREGISTER_EVENT).size(), "3 unregister commands");

        container.remove();
        Dom.flush();
        assertEquals(0, EventRegistry.registeredCount(), "removing subtree cleans up keydown handler too");
    }

    private static void testChangeAndMouseEvents() {
        RecordingSink sink = resetRuntime();

        assertEquals(7, (int) EventRegistry.EVENT_CHANGE, "EVENT_CHANGE constant");
        assertEquals(8, (int) EventRegistry.EVENT_MOUSEENTER, "EVENT_MOUSEENTER constant");
        assertEquals(9, (int) EventRegistry.EVENT_MOUSELEAVE, "EVENT_MOUSELEAVE constant");
        assertEquals(10, (int) EventRegistry.EVENT_MOUSEDOWN, "EVENT_MOUSEDOWN constant");
        assertEquals(11, (int) EventRegistry.EVENT_MOUSEUP, "EVENT_MOUSEUP constant");

        Element checkbox = Dom.createElement("input");
        Element panel = Dom.createElement("div");
        panel.appendChild(checkbox);
        Dom.root().appendChild(panel);

        List<String> events = new ArrayList<>();
        checkbox.onChange(e -> events.add("change:" + e.value()));
        checkbox.onMouseEnter(() -> events.add("enter"));
        checkbox.onMouseLeave(() -> events.add("leave"));
        checkbox.onMouseDown(() -> events.add("down"));
        checkbox.onMouseUp(() -> events.add("up"));
        Dom.flush();

        assertEquals(5, EventRegistry.registeredCount(), "5 change/mouse handlers registered");
        Map<Integer, Integer> cbByEvent = new HashMap<>();
        for (DecodedCmd cmd : sink.commandsOfOpcode(CommandBuffer.OP_REGISTER_EVENT)) {
            cbByEvent.put(cmd.a2(), cmd.a3());
        }
        int changeCb = cbByEvent.get((int) EventRegistry.EVENT_CHANGE);
        int enterCb = cbByEvent.get((int) EventRegistry.EVENT_MOUSEENTER);
        int leaveCb = cbByEvent.get((int) EventRegistry.EVENT_MOUSELEAVE);
        int downCb = cbByEvent.get((int) EventRegistry.EVENT_MOUSEDOWN);
        int upCb = cbByEvent.get((int) EventRegistry.EVENT_MOUSEUP);
        assertEquals(true, changeCb > 0, "CHANGE registration emitted");
        assertEquals(true, enterCb > 0, "MOUSEENTER registration emitted");
        assertEquals(true, leaveCb > 0, "MOUSELEAVE registration emitted");
        assertEquals(true, downCb > 0, "MOUSEDOWN registration emitted");
        assertEquals(true, upCb > 0, "MOUSEUP registration emitted");

        EventRegistry.dispatch(changeCb, EventRegistry.EVENT_CHANGE, "true");
        EventRegistry.dispatch(enterCb, EventRegistry.EVENT_MOUSEENTER, "");
        EventRegistry.dispatch(leaveCb, EventRegistry.EVENT_MOUSELEAVE, "");
        EventRegistry.dispatch(downCb, EventRegistry.EVENT_MOUSEDOWN, "");
        EventRegistry.dispatch(upCb, EventRegistry.EVENT_MOUSEUP, "");
        assertEquals(
                List.of("change:true", "enter", "leave", "down", "up"),
                events,
                "change and mouse event payloads dispatched");

        sink.clear();
        checkbox.onChange(null);
        checkbox.onMouseEnter(null);
        checkbox.onMouseLeave(null);
        checkbox.onMouseDown(null);
        checkbox.onMouseUp(null);
        Dom.flush();
        assertEquals(0, EventRegistry.registeredCount(), "all change/mouse handlers unregistered");
        assertEquals(5, sink.commandsOfOpcode(CommandBuffer.OP_UNREGISTER_EVENT).size(), "5 unregister commands");
    }

    // =========================================================================
    // 4. Dom.mountIf Tests
    // =========================================================================

    private static void testMountIfTogglingAndDisposal() {
        RecordingSink sink = resetRuntime();

        State<Boolean> show = Signal.state(true);
        State<Integer> innerSignal = Signal.state(1);
        AtomicInteger thenMounts = new AtomicInteger();
        AtomicInteger elseMounts = new AtomicInteger();
        AtomicInteger innerEffectRuns = new AtomicInteger();
        int[] thenElId = new int[1];
        int[] elseElId = new int[1];

        Element parent = Dom.createElement("div");
        Dom.root().appendChild(parent);
        AnchorNode anchor = Dom.createAnchor();
        parent.appendChild(anchor);

        Owner root = Signal.createRoot(owner -> Dom.mountIf(
                parent,
                anchor,
                show::get,
                (p, a) -> {
                    thenMounts.incrementAndGet();
                    Element span = Dom.createElement("span");
                    TextNode t = Dom.createText("");
                    span.appendChild(t);
                    span.onClick(() -> {});
                    Signal.effect(() -> {
                        innerEffectRuns.incrementAndGet();
                        t.setText("then:" + innerSignal.get());
                    });
                    p.insertBefore(span, a);
                    thenElId[0] = span.id();
                },
                (p, a) -> {
                    elseMounts.incrementAndGet();
                    Element em = Dom.createElement("p");
                    em.appendChild(Dom.createText("else"));
                    p.insertBefore(em, a);
                    elseElId[0] = em.id();
                }
        ));
        Dom.flush();

        assertEquals(1, thenMounts.get(), "then branch mounted once");
        assertEquals(0, elseMounts.get(), "else branch not mounted");
        assertEquals(1, innerEffectRuns.get(), "inner effect ran once");
        assertEquals(1, EventRegistry.registeredCount(), "then click handler registered");

        // Updating innerSignal works while then branch is mounted
        sink.clear();
        innerSignal.set(2);
        assertEquals(2, innerEffectRuns.get(), "inner effect reacts while mounted");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT).size(), "SET_TEXT emitted");

        // Toggle true -> false
        sink.clear();
        show.set(false);

        assertEquals(1, thenMounts.get(), "then not remounted");
        assertEquals(1, elseMounts.get(), "else mounted once");
        assertEquals(0, EventRegistry.registeredCount(), "then branch click handler cleaned up");

        List<DecodedCmd> removes = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE);
        assertEquals(1, removes.size(), "old then element removed");
        assertEquals(thenElId[0], removes.get(0).a1(), "removed exact then element id");

        List<DecodedCmd> inserts = sink.commandsOfOpcode(CommandBuffer.OP_INSERT_BEFORE);
        assertEquals(1, inserts.size(), "new else element inserted before anchor");
        assertEquals(parent.id(), inserts.get(0).a1(), "parent id");
        assertEquals(elseElId[0], inserts.get(0).a2(), "else element id");
        assertEquals(anchor.id(), inserts.get(0).a3(), "anchor id");

        // Updating innerSignal now MUST NOT run disposed then-branch effect!
        sink.clear();
        innerSignal.set(3);
        assertEquals(2, innerEffectRuns.get(), "disposed inner effect did NOT run");
        assertEquals(0, sink.allCommands().size(), "no commands emitted from disposed branch");

        // Disposing root removes else branch too
        sink.clear();
        root.dispose();
        Dom.flush();
        removes = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE);
        assertEquals(1, removes.size(), "else element removed on root dispose");
        assertEquals(elseElId[0], removes.get(0).a1(), "removed exact else element id");
    }

    private static void testMountIfFragmentAndNestedSameParent() {
        RecordingSink sink = resetRuntime();

        State<Boolean> outer = Signal.state(true);
        State<Boolean> inner = Signal.state(true);

        Element parent = Dom.createElement("div");
        Dom.root().appendChild(parent);
        AnchorNode outerAnchor = Dom.createAnchor();
        parent.appendChild(outerAnchor);

        List<Integer> outerNodeIds = new ArrayList<>();
        int[] innerNodeId = new int[1];

        Signal.createRoot(r -> Dom.mountIf(
                parent,
                outerAnchor,
                outer::get,
                (p, a) -> {
                    Element h2 = Dom.createElement("h2");
                    p.insertBefore(h2, a);
                    outerNodeIds.add(h2.id());

                    AnchorNode innerAnchor = Dom.createAnchor();
                    p.insertBefore(innerAnchor, a);
                    outerNodeIds.add(innerAnchor.id());

                    Dom.mountIf(
                            p,
                            innerAnchor,
                            inner::get,
                            (p2, a2) -> {
                                Element span = Dom.createElement("span");
                                p2.insertBefore(span, a2);
                                innerNodeId[0] = span.id();
                            },
                            null
                    );
                },
                null
        ));
        Dom.flush();

        // Toggle inner false -> ONLY span is removed, NOT h2 or innerAnchor
        sink.clear();
        inner.set(false);
        List<DecodedCmd> removes = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE);
        assertEquals(1, removes.size(), "only inner node removed");
        assertEquals(innerNodeId[0], removes.get(0).a1(), "exact inner node id removed");

        // Toggle inner back true, then outer false -> ALL 3 nodes removed (inner span + h2 + innerAnchor)
        inner.set(true);
        sink.clear();
        outer.set(false);
        removes = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE);
        assertEquals(3, removes.size(), "all 3 nodes (inner + fragment siblings) removed");
        List<Integer> removedIds = removes.stream().map(DecodedCmd::a1).toList();
        assertTrue(removedIds.contains(innerNodeId[0]), "inner span removed");
        assertTrue(removedIds.contains(outerNodeIds.get(0)), "h2 removed");
        assertTrue(removedIds.contains(outerNodeIds.get(1)), "innerAnchor removed");
    }

    // =========================================================================
    // 5. Dom.mountEach Keyed Reconciliation Tests
    // =========================================================================

    private static void testMountEachKeyedReconciliation() {
        RecordingSink sink = resetRuntime();

        State<List<String>> items = Signal.state(List.of("A", "B", "C"));
        Element listEl = Dom.createElement("div");
        Dom.root().appendChild(listEl);
        AnchorNode anchor = Dom.createAnchor();
        listEl.appendChild(anchor);

        Map<String, Integer> mountCounts = new HashMap<>();
        Map<String, Integer> nodeIds = new HashMap<>();
        Map<String, Integer> textIds = new HashMap<>();

        Signal.createRoot(r -> Dom.mountEach(
                listEl,
                anchor,
                items::get,
                item -> item,
                (p, a, item, index) -> {
                    String key = item.get();
                    mountCounts.merge(key, 1, Integer::sum);
                    Element row = Dom.createElement("div");
                    TextNode label = Dom.createText("");
                    row.appendChild(label);
                    Signal.effect(() -> label.setText(index.get() + ":" + item.get()));
                    p.insertBefore(row, a);
                    nodeIds.put(key, row.id());
                    textIds.put(key, label.id());
                }
        ));
        Dom.flush();

        assertEquals(1, mountCounts.get("A"), "A mounted once");
        assertEquals(1, mountCounts.get("B"), "B mounted once");
        assertEquals(1, mountCounts.get("C"), "C mounted once");

        // 1. Append "D" -> existing A, B, C NOT remounted, zero moves!
        sink.clear();
        items.set(List.of("A", "B", "C", "D"));
        assertEquals(1, mountCounts.get("A"), "A not remounted on append");
        assertEquals(1, mountCounts.get("B"), "B not remounted on append");
        assertEquals(1, mountCounts.get("C"), "C not remounted on append");
        assertEquals(1, mountCounts.get("D"), "D mounted once");
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).size(), "no removals");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_INSERT_BEFORE).size(), "only D inserted");

        // 2. Remove "B" -> A, C, D NOT remounted; C & D indices updated via SET_TEXT!
        sink.clear();
        items.set(List.of("A", "C", "D"));
        assertEquals(1, mountCounts.get("A"), "A not remounted");
        assertEquals(1, mountCounts.get("C"), "C not remounted");
        assertEquals(1, mountCounts.get("D"), "D not remounted");
        List<DecodedCmd> removes = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE);
        assertEquals(1, removes.size(), "only B removed");
        assertEquals(nodeIds.get("B"), removes.get(0).a1(), "removed B's node");
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_INSERT_BEFORE).size(), "no moves on remove");

        List<DecodedCmd> textUpdates = sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT);
        assertEquals(2, textUpdates.size(), "C and D index labels updated");
        assertEquals("1:C", textUpdates.get(0).s1(), "C updated to index 1");
        assertEquals("2:D", textUpdates.get(1).s1(), "D updated to index 2");

        // 3. Reorder [A, C, D] -> [D, A, C] -> ZERO remounts, ZERO removes, minimal INSERT_BEFORE + index updates!
        sink.clear();
        items.set(List.of("D", "A", "C"));
        assertEquals(1, mountCounts.get("A"), "A NOT remounted on reorder");
        assertEquals(1, mountCounts.get("C"), "C NOT remounted on reorder");
        assertEquals(1, mountCounts.get("D"), "D NOT remounted on reorder");
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_CREATE_ELEMENT).size(), "zero elements created");
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).size(), "zero nodes removed");

        List<DecodedCmd> moves = sink.commandsOfOpcode(CommandBuffer.OP_INSERT_BEFORE);
        assertTrue(!moves.isEmpty(), "INSERT_BEFORE moves emitted for reorder");

        // Verify simulated DOM order after applying all moves: must be [D, A, C, anchor]
        List<Integer> expectedOrder = List.of(nodeIds.get("D"), nodeIds.get("A"), nodeIds.get("C"), anchor.id());
        // Check by re-reading text updates for new indices 0:D, 1:A, 2:C
        Map<Integer, String> updatedTexts = new HashMap<>();
        for (DecodedCmd cmd : sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT)) {
            updatedTexts.put(cmd.a1(), cmd.s1());
        }
        assertEquals("0:D", updatedTexts.get(textIds.get("D")), "D now index 0");
        assertEquals("1:A", updatedTexts.get(textIds.get("A")), "A now index 1");
        assertEquals("2:C", updatedTexts.get(textIds.get("C")), "C now index 2");

        // Verify no further moves when setting identical order [D, A, C] (new list instance, same contents)
        sink.clear();
        items.set(new ArrayList<>(List.of("D", "A", "C")));
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_INSERT_BEFORE).size(), "already in order => 0 moves");

        // Also test full reverse [D, A, C] -> [C, A, D] by replaying into a mini DOM simulator
        List<Integer> simChildren = new ArrayList<>(expectedOrder);
        sink.clear();
        items.set(List.of("C", "A", "D"));
        for (DecodedCmd cmd : sink.commandsOfOpcode(CommandBuffer.OP_INSERT_BEFORE)) {
            assertEquals(listEl.id(), cmd.a1(), "move in listEl");
            int childId = cmd.a2();
            int anchorId = cmd.a3();
            simChildren.remove(Integer.valueOf(childId));
            int idx = simChildren.indexOf(anchorId);
            simChildren.add(idx, childId);
        }
        assertEquals(
                List.of(nodeIds.get("C"), nodeIds.get("A"), nodeIds.get("D"), anchor.id()),
                simChildren,
                "exact DOM order after reverse"
        );
    }

    private static void testMountEachDuplicateKeys() {
        RecordingSink sink = resetRuntime();

        State<List<String>> items = Signal.state(List.of("Milk", "Milk"));
        Element listEl = Dom.createElement("ul");
        Dom.root().appendChild(listEl);
        AnchorNode anchor = Dom.createAnchor();
        listEl.appendChild(anchor);

        AtomicInteger mounted = new AtomicInteger();
        Signal.createRoot(r -> Dom.mountEach(
                listEl,
                anchor,
                items::get,
                item -> item,
                (p, a, item, index) -> {
                    mounted.incrementAndGet();
                    Element li = Dom.createElement("li");
                    p.insertBefore(li, a);
                }
        ));
        Dom.flush();
        assertEquals(2, mounted.get(), "both duplicate items mounted cleanly");

        sink.clear();
        items.set(List.of("Milk"));
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).size(), "removing one duplicate removes 1 node");
        assertEquals(2, mounted.get(), "remaining duplicate was reused");
    }

    private static void testMountEachElseBranchToggling() {
        RecordingSink sink = resetRuntime();

        State<List<String>> items = Signal.state(List.of());
        Element listEl = Dom.createElement("ul");
        Dom.root().appendChild(listEl);
        AnchorNode anchor = Dom.createAnchor();
        listEl.appendChild(anchor);

        AtomicInteger itemMounts = new AtomicInteger();
        AtomicInteger elseMounts = new AtomicInteger();
        List<Integer> elseNodes = new ArrayList<>();
        List<Integer> itemNodes = new ArrayList<>();

        Signal.createRoot(r -> Dom.mountEach(
                listEl,
                anchor,
                items::get,
                item -> item,
                (p, a, item, index) -> {
                    itemMounts.incrementAndGet();
                    Element li = Dom.createElement("li");
                    p.insertBefore(li, a);
                    itemNodes.add(li.id());
                },
                (p, a) -> {
                    elseMounts.incrementAndGet();
                    Element empty = Dom.createElement("p");
                    empty.appendChild(Dom.createText("No items"));
                    p.insertBefore(empty, a);
                    elseNodes.add(empty.id());
                }
        ));
        Dom.flush();

        assertEquals(0, itemMounts.get(), "no items mounted when initially empty");
        assertEquals(1, elseMounts.get(), "else branch mounted once initially");
        assertEquals(1, elseNodes.size(), "one else node");

        // Empty -> non-empty: else DOM node removed, items mounted.
        sink.clear();
        items.set(List.of("A", "B"));
        assertEquals(2, itemMounts.get(), "two items mounted");
        assertEquals(1, elseMounts.get(), "else branch not remounted");
        List<Integer> removed = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE)
                .stream().map(DecodedCmd::a1).toList();
        assertTrue(removed.contains(elseNodes.get(0)), "else DOM node removed when list becomes non-empty");
        assertEquals(2, itemNodes.size(), "two item nodes recorded");

        // Non-empty -> empty: sole-child {#each} takes the OP_CLEAR_CHILDREN fast path and mounts else.
        sink.clear();
        items.set(List.of());
        assertEquals(2, elseMounts.get(), "else branch remounted on empty transition");
        List<DecodedCmd> clearCmds = sink.commandsOfOpcode(CommandBuffer.OP_CLEAR_CHILDREN);
        assertEquals(1, clearCmds.size(), "sole-child {#each} empty transition emits one CLEAR_CHILDREN");
        assertEquals(listEl.id(), clearCmds.get(0).a1(), "CLEAR_CHILDREN targets the each parent");
        assertTrue(sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).isEmpty(),
                "fast clear emits no per-item REMOVE_NODE commands");
        assertTrue(sink.commandsOfOpcode(CommandBuffer.OP_CREATE_ANCHOR).stream()
                        .anyMatch(c -> c.a1() == anchor.id()),
                "trailing anchor recreated after CLEAR_CHILDREN");
        assertEquals(2, elseNodes.size(), "new else node created");
        List<Integer> simulated = new ArrayList<>(List.of(itemNodes.get(0), itemNodes.get(1), anchor.id()));
        applyTopLevelCommands(simulated, sink.allCommands(), listEl.id());
        assertEquals(List.of(elseNodes.get(1), anchor.id()), simulated,
                "fast clear leaves only the new else branch and recreated anchor");
    }

    private static void testMountEach1000ItemReconciliationStress() {
        RecordingSink sink = resetRuntime();

        final int n = 1000;
        List<Integer> current = new ArrayList<>(n);
        for (int i = 0; i < n; i++) {
            current.add(i);
        }
        State<List<Integer>> items = Signal.state(new ArrayList<>(current));
        Element listEl = Dom.createElement("ul");
        Dom.root().appendChild(listEl);
        AnchorNode anchor = Dom.createAnchor();
        listEl.appendChild(anchor);

        Map<Integer, Integer> nodeByKey = new HashMap<>();
        java.util.concurrent.atomic.AtomicInteger mountCount = new java.util.concurrent.atomic.AtomicInteger();
        Owner root = Signal.createRoot(r -> Dom.mountEach(
                listEl,
                anchor,
                items::get,
                item -> item,
                (p, a, item, index) -> {
                    int key = item.get();
                    mountCount.incrementAndGet();
                    Element li = Dom.createElement("li");
                    li.appendChild(Dom.createText("row-" + key));
                    li.onClick(() -> {});
                    p.insertBefore(li, a);
                    nodeByKey.put(key, li.id());
                }
        ));
        Dom.flush();

        assertEquals(n, mountCount.get(), "1000 rows mounted once");
        assertEquals(n, EventRegistry.registeredCount(), "1000 row handlers registered");
        List<Integer> simChildren = new ArrayList<>(n + 1);
        for (int key : current) {
            simChildren.add(nodeByKey.get(key));
        }
        simChildren.add(anchor.id());

        // 1. Full reversal: every existing row reused, exactly n-1 INSERT_BEFORE moves.
        sink.clear();
        Collections.reverse(current);
        items.set(new ArrayList<>(current));
        Dom.flush();
        assertEquals(n, mountCount.get(), "reverse remounts zero rows");
        List<DecodedCmd> cmds = sink.allCommands();
        assertEquals(n - 1, countOpcode(cmds, CommandBuffer.OP_INSERT_BEFORE),
                "1000-row reversal emits exactly 999 INSERT_BEFORE moves");
        assertEquals(0, countOpcode(cmds, CommandBuffer.OP_CREATE_ELEMENT), "reverse creates no elements");
        assertEquals(0, countOpcode(cmds, CommandBuffer.OP_REMOVE_NODE), "reverse removes no nodes");
        applyTopLevelCommands(simChildren, cmds, listEl.id());
        assertRowOrder(simChildren, current, nodeByKey, anchor.id(), "reverse");

        // 2. Deterministic shuffle: still zero remounts and bounded moves.
        sink.clear();
        Collections.shuffle(current, new Random(12345));
        items.set(new ArrayList<>(current));
        Dom.flush();
        assertEquals(n, mountCount.get(), "shuffle remounts zero rows");
        cmds = sink.allCommands();
        int shuffleMoves = countOpcode(cmds, CommandBuffer.OP_INSERT_BEFORE);
        assertTrue(shuffleMoves > 0, "shuffle emits INSERT_BEFORE moves");
        assertTrue(shuffleMoves <= n, "shuffle INSERT_BEFORE count bounded by n, got " + shuffleMoves);
        assertEquals(0, countOpcode(cmds, CommandBuffer.OP_CREATE_ELEMENT), "shuffle creates no elements");
        assertEquals(0, countOpcode(cmds, CommandBuffer.OP_REMOVE_NODE), "shuffle removes no nodes");
        applyTopLevelCommands(simChildren, cmds, listEl.id());
        assertRowOrder(simChildren, current, nodeByKey, anchor.id(), "shuffle");

        // 3. Insert 100 new keyed rows at deterministic positions.
        sink.clear();
        Random insertRnd = new Random(777);
        List<Integer> withInserted = new ArrayList<>(current);
        for (int i = 0; i < 100; i++) {
            int key = 10_000 + i;
            withInserted.add(insertRnd.nextInt(withInserted.size() + 1), key);
        }
        current = withInserted;
        items.set(new ArrayList<>(current));
        Dom.flush();
        assertEquals(n + 100, mountCount.get(), "100 new rows mounted");
        assertEquals(100, EventRegistry.registeredCount() - n, "100 new row handlers registered");
        cmds = sink.allCommands();
        assertEquals(100, countOpcode(cmds, CommandBuffer.OP_CREATE_ELEMENT), "only new rows created");
        assertEquals(100, countOpcode(cmds, CommandBuffer.OP_INSERT_BEFORE),
                "inserting 100 rows emits exactly 100 INSERT_BEFORE");
        assertEquals(0, countOpcode(cmds, CommandBuffer.OP_REMOVE_NODE), "insert removes no rows");
        applyTopLevelCommands(simChildren, cmds, listEl.id());
        assertRowOrder(simChildren, current, nodeByKey, anchor.id(), "insert");

        // 4. Delete a deterministic subset of existing rows: no reorder moves needed.
        sink.clear();
        Random deleteRnd = new Random(999);
        List<Integer> afterDelete = new ArrayList<>();
        Set<Integer> deletedKeys = new HashSet<>();
        for (int key : current) {
            if (deleteRnd.nextInt(5) == 0) {
                deletedKeys.add(key);
            } else {
                afterDelete.add(key);
            }
        }
        int deletedCount = deletedKeys.size();
        assertTrue(deletedCount > 0 && afterDelete.size() > 0, "delete subset non-trivial");
        current = afterDelete;
        items.set(new ArrayList<>(current));
        Dom.flush();
        assertEquals(n + 100, mountCount.get(), "delete remounts zero rows");
        assertEquals(n + 100 - deletedCount, EventRegistry.registeredCount(),
                "deleted row handlers unregistered");
        cmds = sink.allCommands();
        assertEquals(0, countOpcode(cmds, CommandBuffer.OP_CREATE_ELEMENT), "delete creates no elements");
        assertEquals(0, countOpcode(cmds, CommandBuffer.OP_INSERT_BEFORE), "delete keeps order => no moves");
        List<DecodedCmd> removeCmds = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE);
        assertEquals(deletedCount, removeCmds.size(), "one REMOVE_NODE per deleted key");
        Set<Integer> removedIds = new HashSet<>();
        for (DecodedCmd cmd : removeCmds) {
            removedIds.add(cmd.a1());
        }
        for (int key : deletedKeys) {
            assertTrue(removedIds.contains(nodeByKey.get(key)), "deleted key node removed: " + key);
        }
        applyTopLevelCommands(simChildren, cmds, listEl.id());
        assertRowOrder(simChildren, current, nodeByKey, anchor.id(), "delete");

        // 5. Clear remaining rows: sole-child fast path emits CLEAR_CHILDREN + anchor recreate.
        sink.clear();
        current.clear();
        items.set(new ArrayList<>());
        Dom.flush();
        assertEquals(0, EventRegistry.registeredCount(), "all row handlers cleaned on clear");
        cmds = sink.allCommands();
        assertEquals(1, countOpcode(cmds, CommandBuffer.OP_CLEAR_CHILDREN), "one CLEAR_CHILDREN command");
        assertEquals(listEl.id(), sink.commandsOfOpcode(CommandBuffer.OP_CLEAR_CHILDREN).get(0).a1(),
                "CLEAR_CHILDREN parent");
        assertEquals(0, countOpcode(cmds, CommandBuffer.OP_REMOVE_NODE),
                "fast clear emits no per-row REMOVE_NODE");
        applyTopLevelCommands(simChildren, cmds, listEl.id());
        assertEquals(List.of(anchor.id()), simChildren, "only recreated anchor remains after fast clear");

        // 6. Remount a few rows on the fast-cleared host and verify clean teardown.
        sink.clear();
        current.addAll(List.of(1, 2, 3));
        items.set(new ArrayList<>(current));
        Dom.flush();
        applyTopLevelCommands(simChildren, sink.allCommands(), listEl.id());
        assertRowOrder(simChildren, current, nodeByKey, anchor.id(), "remount after fast clear");
        assertEquals(3, EventRegistry.registeredCount(), "remounted handlers registered");

        root.dispose();
        Dom.flush();
        assertEquals(0, EventRegistry.registeredCount(), "root dispose cleans all handlers");
    }

    private static int countOpcode(List<DecodedCmd> commands, byte opcode) {
        int count = 0;
        for (DecodedCmd cmd : commands) {
            if (cmd.opcode() == opcode) {
                count++;
            }
        }
        return count;
    }

    private static void applyTopLevelCommands(List<Integer> children, List<DecodedCmd> commands, int parentId) {
        for (DecodedCmd cmd : commands) {
            switch (cmd.opcode()) {
                case CommandBuffer.OP_INSERT_BEFORE -> {
                    if (cmd.a1() != parentId) {
                        continue;
                    }
                    int child = cmd.a2();
                    children.remove((Integer) child);
                    int anchorId = cmd.a3();
                    if (anchorId == 0) {
                        children.add(child);
                    } else {
                        int idx = children.indexOf(anchorId);
                        if (idx < 0) {
                            children.add(child);
                        } else {
                            children.add(idx, child);
                        }
                    }
                }
                case CommandBuffer.OP_APPEND_CHILD -> {
                    if (cmd.a1() != parentId) {
                        continue;
                    }
                    int child = cmd.a2();
                    children.remove((Integer) child);
                    children.add(child);
                }
                case CommandBuffer.OP_REMOVE_NODE -> children.remove((Integer) cmd.a1());
                case CommandBuffer.OP_CLEAR_CHILDREN -> {
                    if (cmd.a1() == parentId) {
                        children.clear();
                    }
                }
                default -> {
                    // Node creation, text/attr/event updates do not affect top-level child order.
                }
            }
        }
    }

    private static void assertRowOrder(
            List<Integer> actualChildren,
            List<Integer> expectedKeys,
            Map<Integer, Integer> nodeByKey,
            int anchorId,
            String label
    ) {
        assertEquals(expectedKeys.size() + 1, actualChildren.size(), label + " child count");
        for (int i = 0; i < expectedKeys.size(); i++) {
            assertEquals(
                    nodeByKey.get(expectedKeys.get(i)),
                    actualChildren.get(i),
                    label + " child order at index " + i
            );
        }
        assertEquals(anchorId, actualChildren.get(actualChildren.size() - 1), label + " trailing anchor last");
    }

    private static void testMountEachDuplicateExplicitKeysStrictMode() {
        String prev = System.getProperty("jui.duplicateKeyMode");
        System.setProperty("jui.duplicateKeyMode", "error");
        try {
            resetRuntime();
            State<List<String>> items = Signal.state(List.of("dup", "dup"));
            Element listEl = Dom.createElement("ul");
            Dom.root().appendChild(listEl);
            AnchorNode anchor = Dom.createAnchor();
            listEl.appendChild(anchor);
            assertThrows(
                    IllegalStateException.class,
                    () -> Signal.createRoot(r -> Dom.mountEach(
                            listEl,
                            anchor,
                            items::get,
                            item -> item,
                            (p, a, item, index) -> p.insertBefore(Dom.createElement("li"), a)
                    )),
                    "duplicate explicit keys must fail loudly in strict mode"
            );
        } finally {
            if (prev == null) {
                System.clearProperty("jui.duplicateKeyMode");
            } else {
                System.setProperty("jui.duplicateKeyMode", prev);
            }
        }
    }

    private static void testBranchManagerRangeMoveAndDispose() {
        RecordingSink sink = resetRuntime();

        Element parent = Dom.createElement("div");
        Dom.root().appendChild(parent);
        Element beforeEl = Dom.createElement("i");
        parent.appendChild(beforeEl);
        AnchorNode trailing = Dom.createAnchor();
        parent.appendChild(trailing);
        Dom.flush();

        Element[] branchEl = new Element[1];
        Owner root = Signal.createRoot(rootOwner -> {
            BranchManager<Boolean> manager = new BranchManager<>(parent, trailing, rootOwner);
            manager.mount(Boolean.TRUE, (p, a) -> {
                Element span = Dom.createElement("span");
                p.insertBefore(span, a);
                branchEl[0] = span;
            });
            Dom.flush();

            // Move the whole branch range before an earlier sibling in one contiguous walk.
            sink.clear();
            manager.moveBefore(beforeEl);
            Dom.flush();
            List<DecodedCmd> moves = sink.commandsOfOpcode(CommandBuffer.OP_INSERT_BEFORE);
            assertEquals(1, moves.size(), "moving branch range emits one INSERT_BEFORE");
            assertEquals(parent.id(), moves.get(0).a1(), "move parent");
            assertEquals(branchEl[0].id(), moves.get(0).a2(), "moved branch node");
            assertEquals(beforeEl.id(), moves.get(0).a3(), "move target anchor");
            List<Integer> simulated = new ArrayList<>(List.of(beforeEl.id(), branchEl[0].id(), trailing.id()));
            applyTopLevelCommands(simulated, sink.allCommands(), parent.id());
            assertEquals(List.of(branchEl[0].id(), beforeEl.id(), trailing.id()), simulated,
                    "range moved before earlier sibling");

            // Replacing with an empty branch disposes the prior range content cleanly.
            sink.clear();
            manager.mount(Boolean.FALSE, null);
            Dom.flush();
            assertTrue(manager.hasActiveBranch(), "empty branch is still an active branch");
            assertTrue(manager.isActive(Boolean.FALSE), "active key updated for empty branch");
            List<DecodedCmd> removes = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE);
            assertEquals(1, removes.size(), "replacing branch removes previous DOM");
            assertEquals(branchEl[0].id(), removes.get(0).a1(), "removed previous branch node");
        });

        assertTrue(branchEl[0] != null, "branch node mounted");
        sink.clear();
        root.dispose();
        Dom.flush();
        assertEquals(0, EventRegistry.registeredCount(), "no handlers leaked by branch manager");
        assertTrue(sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).isEmpty(),
                "disposing branch manager removes only internal anchors");
    }

    private static void testMountKeyRemountsAndDisposesBranch() {
        RecordingSink sink = resetRuntime();

        State<Integer> key = Signal.state(1);
        State<Integer> tick = Signal.state(0);
        Element host = Dom.createElement("div");
        Dom.root().appendChild(host);
        AnchorNode anchor = Dom.createAnchor();
        host.appendChild(anchor);

        AtomicInteger mounts = new AtomicInteger();
        Map<Integer, Integer> nodeByKey = new HashMap<>();
        List<State<Integer>> innerStates = new ArrayList<>();
        List<Integer> textByKey = new ArrayList<>();

        Signal.createRoot(r -> Dom.mountKey(
                host,
                anchor,
                () -> {
                    tick.get();
                    return key.get();
                },
                (p, a) -> {
                    mounts.incrementAndGet();
                    Element span = Dom.createElement("span");
                    span.onClick(() -> {});
                    TextNode text = Dom.createText("");
                    span.appendChild(text);
                    State<Integer> inner = Signal.state(0);
                    innerStates.add(inner);
                    Signal.effect(() -> text.setText("k=" + key.get() + ":" + inner.get()));
                    p.insertBefore(span, a);
                    nodeByKey.put(key.get(), span.id());
                    textByKey.add(text.id());
                }
        ));
        Dom.flush();

        assertEquals(1, mounts.get(), "key branch mounted on initial run");
        assertEquals(1, EventRegistry.registeredCount(), "inner handler registered");
        int key1Node = nodeByKey.get(1);
        int key1Text = textByKey.get(0);

        // Re-run effect with same key via unrelated tracked dep -> no remount.
        sink.clear();
        tick.set(1);
        assertEquals(1, mounts.get(), "same key does not remount");
        assertEquals(0, sink.allCommands().size(), "same key emits no DOM commands");

        // Change key -> previous branch owner disposed, DOM removed, fresh branch mounted.
        sink.clear();
        key.set(2);
        assertEquals(2, mounts.get(), "changed key remounts branch");
        List<Integer> removed = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE)
                .stream().map(DecodedCmd::a1).toList();
        assertTrue(removed.contains(key1Node), "old keyed branch DOM removed");
        assertEquals(1, EventRegistry.registeredCount(), "old handler disposed, new one registered");
        assertTrue(nodeByKey.get(2) != key1Node, "new branch uses a new DOM node");

        // Mutating old branch-local state no longer drives its disposed effect.
        sink.clear();
        innerStates.get(0).set(42);
        assertEquals(0, sink.allCommands().size(), "disposed branch state has no subscribers");
        assertEquals(2, innerStates.size(), "new branch has its own fresh reactive state");
        assertTrue(key1Text != textByKey.get(1), "new branch created a new text node");
    }

    // =========================================================================
    // 6. Hand-Written "Slice 1" Counter + TodoRow Component (SPEC Section 6)
    // =========================================================================

    /**
     * Hand-written equivalent of compiled {@code examples/counter/TodoRow.jui} using the static {@code Props} builder pattern.
     */
    private static final class HandWrittenTodoRow implements Component {
        private static final String SCOPE = "jui-todorow";
        private static int totalMounts = 0;

        public static final class Props {
            private Supplier<Integer> index;
            private Supplier<String> label;
            private Supplier<Runnable> onRemove = () -> (() -> {});
            private Slot children;

            public Props index(Supplier<Integer> s) { this.index = s; return this; }
            public Props index(Integer v) { return index(() -> v); }
            public Props label(Supplier<String> s) { this.label = s; return this; }
            public Props label(String v) { return label(() -> v); }
            public Props onRemove(Supplier<Runnable> s) { this.onRemove = s; return this; }
            public Props onRemove(Runnable v) { return onRemove(() -> v); }
            public Props children(Slot slot) { this.children = slot; return this; }

            public HandWrittenTodoRow build() {
                return new HandWrittenTodoRow(index, label, onRemove, children);
            }
        }

        private final Supplier<Integer> index;
        private final Supplier<String> label;
        private final Supplier<Runnable> onRemove;
        private final Slot children;

        private HandWrittenTodoRow(
                Supplier<Integer> index,
                Supplier<String> label,
                Supplier<Runnable> onRemove,
                Slot children
        ) {
            this.index = Objects.requireNonNull(index, "index");
            this.label = Objects.requireNonNull(label, "label");
            this.onRemove = onRemove != null ? onRemove : () -> (() -> {});
            this.children = children;
        }

        @Override
        public void mount(Element parent, Node anchor) {
            totalMounts++;
            Element div = Dom.createElement("div")
                    .setClass("flex flex-row items-center justify-between px-3 py-2 row " + SCOPE);
            Element span = Dom.createElement("span").setClass("row-text " + SCOPE);
            TextNode labelText = Dom.createText("");
            span.appendChild(labelText);
            Signal.effect(() -> labelText.setText((index.get() + 1) + ". " + label.get()));

            Element removeBtn = Dom.createElement("button")
                    .setClass("remove-btn " + SCOPE)
                    .onClick(() -> onRemove.get().run());
            removeBtn.appendChild(Dom.createText("Remove"));

            div.appendChild(span).appendChild(removeBtn);
            if (children != null) {
                children.mount(div, null);
            }
            parent.insertBefore(div, anchor);
        }
    }

    /**
     * Hand-written equivalent of compiled {@code examples/counter/App.jui}.
     */
    private static final class HandWrittenCounterApp implements Component {
        private static final String SCOPE = "jui-app";

        final State<Integer> count = Signal.state(0);
        final State<String> draft = Signal.state("");
        final State<List<String>> items = Signal.state(new ArrayList<>(List.of(
                "Build FFM bridge",
                "Write Tree-sitter grammar",
                "Compile Java reactivity"
        )));
        final Derived<Integer> doubled = Signal.derived(() -> count.get() * 2);
        final Derived<Boolean> isEmpty = Signal.derived(() -> items.get().isEmpty());

        Element incButton;
        Element inputEl;
        Element addButton;
        TextNode countText;

        void addItem() {
            String d = draft.get();
            if (d == null || d.isBlank()) {
                return;
            }
            List<String> next = new ArrayList<>(items.get());
            next.add(d.trim());
            items.set(next);
            draft.set("");
        }

        void removeItem(int idx) {
            List<String> current = items.get();
            if (idx < 0 || idx >= current.size()) {
                return;
            }
            List<String> next = new ArrayList<>(current);
            next.remove(idx);
            items.set(next);
        }

        @Override
        public void mount(Element parent, Node anchor) {
            Dom.registerCssRule(".app-shell." + SCOPE, "background-color: #11111b; color: #cdd6f4;");
            Dom.registerCssRule(".btn." + SCOPE + ":hover", "background-color: #45475a;");

            Element shell = Dom.createElement("div")
                    .setClass("flex flex-col gap-4 p-6 w-full h-full app-shell " + SCOPE);

            Element counterCard = Dom.createElement("div").setClass("flex flex-col gap-2 p-5 card " + SCOPE);
            Element p = Dom.createElement("p").setClass("subtitle " + SCOPE);
            countText = Dom.createText("");
            p.appendChild(countText);
            Signal.effect(() -> countText.setText("Count: " + count.get() + " (doubled = " + doubled.get() + ")"));

            incButton = Dom.createElement("button")
                    .setClass("btn btn-primary " + SCOPE)
                    .onClick(() -> count.update(c -> c + 1));
            incButton.appendChild(Dom.createText("+1 Increment"));
            counterCard.appendChild(p).appendChild(incButton);

            Element todoCard = Dom.createElement("div").setClass("flex flex-col gap-3 p-5 card " + SCOPE);
            Element inputRow = Dom.createElement("div").setClass("flex flex-row gap-2 " + SCOPE);
            inputEl = Dom.createElement("input")
                    .setClass("input " + SCOPE)
                    .setAttr("placeholder", "Type a new task...")
                    .onInput(e -> draft.set(e.value()));
            Signal.effect(() -> inputEl.setAttr("value", draft.get()));

            addButton = Dom.createElement("button")
                    .setClass("btn btn-primary " + SCOPE)
                    .onClick(this::addItem);
            addButton.appendChild(Dom.createText("Add"));
            inputRow.appendChild(inputEl).appendChild(addButton);
            todoCard.appendChild(inputRow);

            AnchorNode ifAnchor = Dom.createAnchor();
            todoCard.appendChild(ifAnchor);
            Dom.mountIf(
                    todoCard,
                    ifAnchor,
                    isEmpty::get,
                    (branchParent, branchAnchor) -> {
                        Element muted = Dom.createElement("p").setClass("muted " + SCOPE);
                        muted.appendChild(Dom.createText("No tasks left — add one above!"));
                        branchParent.insertBefore(muted, branchAnchor);
                    },
                    (branchParent, branchAnchor) -> {
                        Element listDiv = Dom.createElement("div").setClass("flex flex-col gap-2 " + SCOPE);
                        AnchorNode eachAnchor = Dom.createAnchor();
                        listDiv.appendChild(eachAnchor);
                        Dom.mountEach(
                                listDiv,
                                eachAnchor,
                                items::get,
                                item -> item,
                                (eachParent, rowAnchor, item, i) -> new HandWrittenTodoRow.Props()
                                        .index(i)
                                        .label(item)
                                        .onRemove(() -> removeItem(i.get()))
                                        .build()
                                        .mount(eachParent, rowAnchor)
                        );
                        branchParent.insertBefore(listDiv, branchAnchor);
                    }
            );

            shell.appendChild(counterCard).appendChild(todoCard);
            parent.insertBefore(shell, anchor);
        }
    }

    private static void testSlice1CounterAndTodoRowEndToEnd() {
        RecordingSink sink = resetRuntime();
        HandWrittenTodoRow.totalMounts = 0;

        HandWrittenCounterApp app = new HandWrittenCounterApp();
        Owner root = Signal.createRoot(owner -> app.mount(Dom.root()));
        Dom.flush();

        // Check initial mount emitted CSS rules + 3 TodoRows + initial count text
        assertEquals(2, sink.commandsOfOpcode(CommandBuffer.OP_REGISTER_CSS_RULE).size(), "2 CSS rules registered");
        assertEquals(3, HandWrittenTodoRow.totalMounts, "3 TodoRows mounted initially");

        // Locate callback IDs registered during mount
        Map<Integer, Integer> clickCbByNode = new HashMap<>();
        int inputCb = 0;
        List<Integer> removeBtnCbs = new ArrayList<>();
        for (DecodedCmd cmd : sink.commandsOfOpcode(CommandBuffer.OP_REGISTER_EVENT)) {
            int nodeId = cmd.a1();
            int type = cmd.a2();
            int cbId = cmd.a3();
            if (type == EventRegistry.EVENT_CLICK) {
                clickCbByNode.put(nodeId, cbId);
                if (nodeId != app.incButton.id() && nodeId != app.addButton.id()) {
                    removeBtnCbs.add(cbId);
                }
            } else if (type == EventRegistry.EVENT_INPUT && nodeId == app.inputEl.id()) {
                inputCb = cbId;
            }
        }
        assertEquals(3, removeBtnCbs.size(), "3 TodoRow remove buttons registered");

        // 1. Click "+1 Increment" -> MUST emit ONLY ONE single SET_TEXT command!
        sink.clear();
        EventRegistry.dispatch(clickCbByNode.get(app.incButton.id()), EventRegistry.EVENT_CLICK, "");
        assertEquals(1, sink.flushCount(), "click triggers 1 flush");
        assertEquals(1, sink.allCommands().size(), "fine-grained click emits ONLY 1 command!");
        DecodedCmd countUpdate = sink.allCommands().get(0);
        assertEquals(CommandBuffer.OP_SET_TEXT, countUpdate.opcode(), "single SET_TEXT");
        assertEquals(app.countText.id(), countUpdate.a1(), "targets countText node");
        assertEquals("Count: 1 (doubled = 2)", countUpdate.s1(), "updated text");

        // 2. Type into input and click Add -> appends 4th TodoRow without remounting existing 3!
        sink.clear();
        EventRegistry.dispatch(inputCb, EventRegistry.EVENT_INPUT, "Ship JUI v0.1");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR).size(), "input updates value attr");

        sink.clear();
        EventRegistry.dispatch(clickCbByNode.get(app.addButton.id()), EventRegistry.EVENT_CLICK, "");
        assertEquals(4, HandWrittenTodoRow.totalMounts, "only 1 new TodoRow mounted (total 4)");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_INSERT_BEFORE).size(), "new row inserted");
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).size(), "no removals");
        // Capture 4th row's remove callback
        for (DecodedCmd cmd : sink.commandsOfOpcode(CommandBuffer.OP_REGISTER_EVENT)) {
            if (cmd.a2() == EventRegistry.EVENT_CLICK) {
                removeBtnCbs.add(cmd.a3());
            }
        }
        assertEquals(4, removeBtnCbs.size(), "now 4 remove buttons");

        // 3. Click Remove on first item -> removes ONLY 1 node, updates remaining 3 indices via SET_TEXT!
        sink.clear();
        EventRegistry.dispatch(removeBtnCbs.get(0), EventRegistry.EVENT_CLICK, "");
        assertEquals(4, HandWrittenTodoRow.totalMounts, "ZERO remounts when removing first row");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).size(), "1 row removed");
        List<DecodedCmd> reindexed = sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT);
        assertEquals(3, reindexed.size(), "remaining 3 rows re-indexed");
        assertEquals("1. Write Tree-sitter grammar", reindexed.get(0).s1(), "row 0 label");
        assertEquals("2. Compile Java reactivity", reindexed.get(1).s1(), "row 1 label");
        assertEquals("3. Ship JUI v0.1", reindexed.get(2).s1(), "row 2 label");

        // 4. Remove all remaining 3 items -> {#if isEmpty} switches to empty message cleanly!
        EventRegistry.dispatch(removeBtnCbs.get(1), EventRegistry.EVENT_CLICK, "");
        EventRegistry.dispatch(removeBtnCbs.get(2), EventRegistry.EVENT_CLICK, "");
        sink.clear();
        EventRegistry.dispatch(removeBtnCbs.get(3), EventRegistry.EVENT_CLICK, "");

        assertTrue(app.isEmpty.get(), "isEmpty is now true");
        List<DecodedCmd> emptyTexts = sink.commandsOfOpcode(CommandBuffer.OP_CREATE_TEXT);
        assertTrue(
                emptyTexts.stream().anyMatch(c -> "No tasks left — add one above!".equals(c.s1())),
                "empty message mounted when last item removed"
        );
        // Only incButton, inputEl, addButton handlers remain (all 4 TodoRow click handlers were cleaned up!)
        assertEquals(3, EventRegistry.registeredCount(), "only persistent app handlers remain");

        root.dispose();
    }

    private static void testSnippetInterfacesAndMountRenderReactivity() {
        RecordingSink sink = resetRuntime();

        // Snippet0 extends Slot (children(Slot) compatible).
        Slot asSlot = (Slot) (Snippet0) (parent, anchor) -> {};
        assertTrue(asSlot != null, "Snippet0 is assignable to Slot");
        Supplier<String> s1 = () -> "x";
        Snippet1<String> snippet1 = (p, a, x) -> {};
        Snippet2<String, Integer> snippet2 = (p, a, x, y) -> {};
        Snippet3<String, Integer, Boolean> snippet3 = (p, a, x, y, z) -> {};
        Snippet4<String, Integer, Boolean, Double> snippet4 = (p, a, w, x, y, z) -> {};
        assertTrue(snippet1 != null && snippet2 != null && snippet3 != null && snippet4 != null, "snippet arities");
        assertTrue(s1.get().equals("x"), "supplier smoke");

        State<String> name = Signal.state("A");
        State<Integer> count = Signal.state(0);
        AtomicInteger mounts = new AtomicInteger();
        Snippet2<String, Integer> row = (parent, anchor, n, c) -> {
            mounts.incrementAndGet();
            Element span = Dom.createElement("span");
            parent.insertBefore(span, anchor);
            Signal.renderEffect(() -> span.setAttr("data-v", n.get() + ":" + c.get()));
        };

        State<Snippet2<String, Integer>> currentRow = Signal.state(row);
        Element host = Dom.createElement("div");
        Dom.root().appendChild(host);
        Dom.flush();

        sink.clear();
        Dom.mountRender(
                host,
                null,
                currentRow::get,
                false,
                (snip, p, a) -> ((Snippet2<String, Integer>) snip)
                        .mount(p, a, name::get, count::get));
        Dom.flush();
        assertEquals(1, mounts.get(), "initial snippet mounts once");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_CREATE_ELEMENT).size(), "one span created");
        assertEquals("A:0", sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR).get(0).s2(), "initial snippet attr");

        // Argument updates are reactive in-place: no remount, no DOM create/insert/remove.
        sink.clear();
        Signal.batch(() -> {
            name.set("B");
            count.set(7);
        });
        Dom.flush();
        assertEquals(1, mounts.get(), "argument updates must NOT remount snippet");
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_CREATE_ELEMENT).size(), "no new element on arg update");
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).size(), "no removal on arg update");
        List<DecodedCmd> attrCmds = sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR);
        assertEquals(1, attrCmds.size(), "only in-place attr update");
        assertEquals("B:7", attrCmds.get(0).s2(), "updated snippet argument values");

        // Swapping the snippet reference disposes and remounts cleanly.
        sink.clear();
        AtomicInteger remounts = new AtomicInteger();
        Snippet2<String, Integer> row2 = (parent, anchor, n, c) -> {
            remounts.incrementAndGet();
            Element em = Dom.createElement("em");
            parent.insertBefore(em, anchor);
            TextNode emText = Dom.createText("");
            em.appendChild(emText);
            Signal.renderEffect(() -> emText.setText(n.get() + "#" + c.get()));
        };
        currentRow.set(row2);
        Dom.flush();
        assertEquals(1, remounts.get(), "new snippet identity mounts");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).size(), "old snippet DOM removed");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_CREATE_ELEMENT).size(), "new snippet DOM created");
        assertEquals("B#7", lastSetText(sink), "new snippet rendered with current args");

        // Optional snippet toggling null <-> non-null renders nothing / remounts.
        State<Snippet0> optionalHeader = Signal.state(null);
        Element host2 = Dom.createElement("div");
        Dom.root().appendChild(host2);
        Dom.flush();
        sink.clear();
        Dom.mountRender(host2, null, optionalHeader::get, true, (snip, p, a) -> ((Slot) snip).mount(p, a));
        Dom.flush();
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_CREATE_ELEMENT).size(), "null optional renders nothing");

        sink.clear();
        Snippet0 header = (parent, anchor) -> {
            Element h2 = Dom.createElement("h2");
            parent.insertBefore(h2, anchor);
            TextNode headerText = Dom.createText("Header");
            h2.appendChild(headerText);
        };
        optionalHeader.set(header);
        Dom.flush();
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_CREATE_ELEMENT).size(), "optional header mounts");
        assertEquals(
                "Header",
                sink.commandsOfOpcode(CommandBuffer.OP_CREATE_TEXT).get(0).s1(),
                "header text rendered");

        sink.clear();
        optionalHeader.set(null);
        Dom.flush();
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).size(), "null toggle removes header DOM");

        // Required snippet that is null throws a clear NPE rather than failing silently.
        State<Snippet0> missing = Signal.state(null);
        NullPointerException npe = assertThrows(
                NullPointerException.class,
                () -> Dom.mountRender(host2, null, missing::get, false, (snip, p, a) -> ((Slot) snip).mount(p, a)),
                "non-optional null snippet should throw NPE");
        assertTrue(npe.getMessage() != null && npe.getMessage().contains("null snippet"), "clear NPE message: " + npe.getMessage());
    }

    // =========================================================================
    // 7. DOM Diff Caches & Protocol v0.2 New Opcodes Tests
    // =========================================================================

    private static void testDomDiffCachesAndNewOpcodes() {
        RecordingSink sink = resetRuntime();

        // TextNode diff cache: setText("same") twice emits only 1 SET_TEXT.
        TextNode text = Dom.createText("same");
        text.setText("same");
        text.setText("same");
        Dom.flush();
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT).size(),
                "setText same twice emits 1 SET_TEXT");
        assertEquals("same", sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT).get(0).s1(),
                "emitted text value");
        sink.clear();
        text.setText("changed");
        text.setText("changed");
        Dom.flush();
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT).size(),
                "setText changed twice emits 1 SET_TEXT");

        // Element class diff cache: setClass("same") twice emits only 1 SET_CLASS.
        sink.clear();
        Element div = Dom.createElement("div");
        div.setClass("same");
        div.setClass("same");
        Dom.flush();
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_SET_CLASS).size(),
                "setClass same twice emits 1 SET_CLASS");
        div.setClass("changed");
        div.setClass("changed");
        Dom.flush();
        assertEquals(2, sink.commandsOfOpcode(CommandBuffer.OP_SET_CLASS).size(),
                "class change then same emits 1 additional SET_CLASS");

        // Element attr diff cache: setAttr("title", "same") twice emits only 1 SET_ATTR.
        sink.clear();
        div.setAttr("title", "same");
        div.setAttr("title", "same");
        Dom.flush();
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR).size(),
                "setAttr title same twice emits 1 SET_ATTR");

        // setAttr(key, null) delegates to removeAttr; second remove is suppressed by cache.
        sink.clear();
        div.setAttr("title", null);
        div.setAttr("title", null);
        div.removeAttr("TITLE");
        Dom.flush();
        List<DecodedCmd> removals = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_ATTR);
        assertEquals(1, removals.size(), "removeAttr repeated twice emits 1 REMOVE_ATTR");
        assertEquals(div.id(), removals.get(0).a1(), "REMOVE_ATTR node id");
        assertEquals("title", removals.get(0).s1(), "REMOVE_ATTR key");

        // removeAttr on never-set attribute is a no-op; changing attr again emits.
        sink.clear();
        div.removeAttr("never-set");
        div.setAttr("title", "again");
        Dom.flush();
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_ATTR).size(),
                "removing never-set attr emits nothing");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR).size(),
                "setAttr after remove emits SET_ATTR");

        // syncAttrFromNative updates cache without emitting and suppresses matching setAttr.
        sink.clear();
        div.syncAttrFromNative("title", "again");
        div.setAttr("title", "again");
        div.syncAttrFromNative("data-native", "v");
        div.setAttr("data-native", "v");
        Dom.flush();
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR).size(),
                "syncAttrFromNative updates cache without emitting");

        // Dom.createAnchor emits CREATE_ANCHOR and returns AnchorNode.
        sink.clear();
        AnchorNode anchor = Dom.createAnchor();
        Dom.root().appendChild(anchor);
        Dom.flush();
        assertTrue(anchor instanceof Node, "AnchorNode extends Node");
        List<DecodedCmd> anchors = sink.commandsOfOpcode(CommandBuffer.OP_CREATE_ANCHOR);
        assertEquals(1, anchors.size(), "CREATE_ANCHOR emitted");
        assertEquals(anchor.id(), anchors.get(0).a1(), "anchor node id");
        assertEquals(0, sink.commandsOfOpcode(CommandBuffer.OP_CREATE_TEXT).size(),
                "anchor does not emit CREATE_TEXT");

        // Dom.clearCssRules emits CLEAR_CSS_RULES.
        sink.clear();
        Dom.registerCssRule(".x", "color: red;");
        Dom.clearCssRules();
        Dom.flush();
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_CLEAR_CSS_RULES).size(),
                "CLEAR_CSS_RULES emitted");
    }

    private static void testControlledInputResetEdgeCase() {
        RecordingSink sink = resetRuntime();

        State<String> draft = Signal.state("");
        Element input = Dom.createElement("input");
        input.onInput(e -> draft.set(e.value()));
        Signal.effect(() -> input.setAttr("value", draft.get()));
        Dom.root().appendChild(input);
        Dom.flush();

        int inputCb = 0;
        for (DecodedCmd cmd : sink.commandsOfOpcode(CommandBuffer.OP_REGISTER_EVENT)) {
            if (cmd.a2() == EventRegistry.EVENT_INPUT) {
                inputCb = cmd.a3();
            }
        }
        assertTrue(inputCb != 0, "input callback registered");
        assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR).size(),
                "initial controlled value emitted");
        assertEquals("", sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR).get(0).s2(),
                "initial controlled value is empty");

        // Native keystrokes mutate the Rust-side value; dispatch EVENT_INPUT with the new text.
        sink.clear();
        input.syncAttrFromNative("value", "abc");
        EventRegistry.dispatch(inputCb, EventRegistry.EVENT_INPUT, "abc");
        assertEquals("abc", draft.get(), "draft updated from input event");
        List<DecodedCmd> typedAttrs = sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR);
        assertEquals(1, typedAttrs.size(), "typing emits value attr update");
        assertEquals("value", typedAttrs.get(0).s1(), "typed attr key");
        assertEquals("abc", typedAttrs.get(0).s2(), "typed attr value");

        // Resetting bound state to "" MUST always emit SET_ATTR("value", "").
        sink.clear();
        draft.set("");
        Dom.flush();
        List<DecodedCmd> resetAttrs = sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR);
        assertEquals(1, resetAttrs.size(), "reset to empty always emits SET_ATTR");
        assertEquals("value", resetAttrs.get(0).s1(), "reset attr key");
        assertEquals("", resetAttrs.get(0).s2(), "reset attr value is empty");

        // Even if Java's cached value matches the reset value while native diverged,
        // controlled value updates on <input>/<textarea> are never cache-suppressed.
        sink.clear();
        input.syncAttrFromNative("value", "diverged-native");
        input.setAttr("value", "");
        Dom.flush();
        List<DecodedCmd> forcedReset = sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR);
        assertEquals(1, forcedReset.size(),
                "reset emits even when cache diverges/matches");
        assertEquals("", forcedReset.get(0).s2(), "forced reset value is empty");

        // If cache still holds "" from mount while native diverged without sync, reset still emits.
        sink.clear();
        Element staleInput = Dom.createElement("input");
        staleInput.setAttr("value", "");
        Dom.flush();
        sink.clear();
        staleInput.setAttr("value", "");
        Dom.flush();
        List<DecodedCmd> staleReset = sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR);
        assertEquals(1, staleReset.size(),
                "input value set is never suppressed even when cached value equals new value");
        assertEquals("", staleReset.get(0).s2(), "stale reset value is empty");

        // <textarea> gets the same controlled value protection.
        sink.clear();
        Element textarea = Dom.createElement("textarea");
        textarea.setAttr("value", "x");
        textarea.setAttr("value", "x");
        Dom.flush();
        assertEquals(2, sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR).size(),
                "textarea value updates are never cache-suppressed");
    }

    // =========================================================================
    // 6. {#await}, Error Boundaries, createSubscriber & Resource Tests
    // =========================================================================

    private static void testMountAwaitCompletedPendingStaleCatchAndUnwrap() {
        resetRuntime();
        App.setDispatcher(task -> {
            Signal.batch(task);
            Dom.flush();
        });
        try {
            Element host = Dom.createElement("div");
            Dom.root().appendChild(host);
            AnchorNode anchor = Dom.createAnchor();
            host.appendChild(anchor);

            State<CompletableFuture<String>> future =
                    Signal.state(CompletableFuture.completedFuture("ok"));
            AtomicInteger pendingMounts = new AtomicInteger();
            List<String> log = new ArrayList<>();

            Owner root = Signal.createRoot(r -> Dom.mountAwait(
                    host,
                    anchor,
                    future::get,
                    (p, a) -> {
                        pendingMounts.incrementAndGet();
                        log.add("pending");
                    },
                    (p, a, val) -> log.add("then:" + val),
                    (p, a, err) -> log.add("catch:" + err.getClass().getSimpleName() + ":" + err.getMessage())
            ));
            Dom.flush();

            assertEquals(0, pendingMounts.get(), "already-completed future never mounts pending");
            assertEquals(List.of("then:ok"), log, "completed future mounts then synchronously");

            CompletableFuture<String> pending = new CompletableFuture<>();
            future.set(pending);
            assertEquals(1, pendingMounts.get(), "pending future mounts pending branch");
            assertEquals("pending", log.get(log.size() - 1), "pending is active");

            pending.complete("later");
            assertEquals("then:later", log.get(log.size() - 1), "pending transitions to then");

            // Switch future before stale completion: stale completion must be ignored.
            CompletableFuture<String> stale = new CompletableFuture<>();
            future.set(stale);
            CompletableFuture<String> fresh = new CompletableFuture<>();
            future.set(fresh);
            int pendingBeforeStale = pendingMounts.get();
            stale.complete("stale");
            assertTrue(!log.contains("then:stale"), "stale settlement ignored: " + log);
            assertEquals("pending", log.get(log.size() - 1), "pending remains mounted after stale settlement");

            fresh.complete("fresh");
            assertEquals("then:fresh", log.get(log.size() - 1), "fresh settlement mounts then");
            assertEquals(pendingBeforeStale, pendingMounts.get(), "fresh completion does not remount pending");

            // Synchronously completed exceptional future: no pending, unwrapped cause.
            future.set(CompletableFuture.failedFuture(new IllegalStateException("sync boom")));
            assertEquals(
                    "catch:IllegalStateException:sync boom",
                    log.get(log.size() - 1),
                    "completed exceptional future unwraps CompletionException"
            );
            assertEquals(pendingBeforeStale, pendingMounts.get(), "failed completed future never mounts pending");

            // Pending future completing exceptionally: unwrap CompletionException to real cause.
            CompletableFuture<String> asyncFail = new CompletableFuture<>();
            future.set(asyncFail);
            asyncFail.completeExceptionally(new IllegalArgumentException("async boom"));
            assertEquals(
                    "catch:IllegalArgumentException:async boom",
                    log.get(log.size() - 1),
                    "async failure surfaces real cause"
            );

            root.dispose();
            Dom.flush();
        } finally {
            App.clearDispatcher();
        }
    }

    private static void testMountBoundarySyncAndEffectErrorsDisposeAndReset() {
        RecordingSink sink = resetRuntime();

        Element host = Dom.createElement("div");
        Dom.root().appendChild(host);
        AnchorNode anchor = Dom.createAnchor();
        host.appendChild(anchor);

        State<Boolean> failMount = Signal.state(true);
        State<Boolean> explode = Signal.state(false);
        List<Throwable> reported = new ArrayList<>();
        List<String> failedMessages = new ArrayList<>();
        AtomicReference<Runnable> resetRef = new AtomicReference<>();
        AtomicInteger primaryMounts = new AtomicInteger();

        Snippet2<Throwable, Runnable> failedSnippet = (p, a, supErr, supReset) -> {
            failedMessages.add(supErr.get().getMessage());
            Element box = Dom.createElement("div");
            Element button = Dom.createElement("button");
            button.onClick(() -> {
                Runnable reset = supReset.get();
                if (reset != null) {
                    reset.run();
                }
            });
            box.appendChild(button);
            p.insertBefore(box, a);
        };

        Owner root = Signal.createRoot(r -> Dom.mountBoundary(
                host,
                anchor,
                (p, a) -> {
                    primaryMounts.incrementAndGet();
                    // Leak a partial DOM node + listener before a possible mount failure.
                    Element leaked = Dom.createElement("div");
                    leaked.onClick(() -> {});
                    p.insertBefore(leaked, a);
                    if (Boolean.TRUE.equals(failMount.get())) {
                        throw new IllegalStateException("mount boom");
                    }
                    Element ok = Dom.createElement("p");
                    ok.appendChild(Dom.createText("ok"));
                    p.insertBefore(ok, a);
                    Signal.effect(() -> {
                        if (Boolean.TRUE.equals(explode.get())) {
                            throw new IllegalArgumentException("effect boom");
                        }
                    });
                },
                (err, reset) -> {
                    reported.add(err);
                    resetRef.set(reset);
                },
                failedSnippet
        ));
        Dom.flush();

        assertEquals(1, primaryMounts.get(), "primary attempted once before failure");
        assertEquals(1, reported.size(), "sync mount error reported");
        assertTrue(reported.get(0) instanceof IllegalStateException, "original mount error type");
        assertEquals("mount boom", reported.get(0).getMessage(), "original mount error message");
        assertEquals(List.of("mount boom"), failedMessages, "failed snippet mounted");
        assertEquals(1, EventRegistry.registeredCount(),
                "leaked primary listener disposed; only failed reset button remains");

        // Recover: clear failing condition then click reset (resetRef runnable from onerror).
        failMount.set(false);
        resetRef.get().run();
        Dom.flush();
        assertEquals(2, primaryMounts.get(), "reset remounts primary");
        assertEquals(1, failedMessages.size(), "failed branch disposed on reset");
        assertEquals(1, EventRegistry.registeredCount(), "primary mount listener active again");

        // Reactive effect failure is also caught and disposes primary DOM/listeners.
        sink.clear();
        explode.set(true);
        assertEquals(2, reported.size(), "reactive effect error reported");
        assertTrue(reported.get(1) instanceof IllegalArgumentException, "original effect error type");
        assertEquals("effect boom", reported.get(1).getMessage(), "effect error message");
        assertTrue(failedMessages.contains("effect boom"), "failed snippet rendered effect error");
        assertEquals(1, EventRegistry.registeredCount(),
                "primary listener disposed after effect failure; failed reset button only");
        assertTrue(!sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE).isEmpty(),
                "failed primary DOM nodes removed");

        // Recover from effect error by clearing condition and resetting.
        explode.set(false);
        resetRef.get().run();
        Dom.flush();
        assertEquals(3, primaryMounts.get(), "primary remounted after effect error reset");

        root.dispose();
        Dom.flush();
        assertEquals(0, EventRegistry.registeredCount(), "all listeners removed on dispose");
    }

    private static void testMountBoundaryFailedSnippetErrorsPropagateToParent() {
        resetRuntime();
        Element host = Dom.createElement("div");
        Dom.root().appendChild(host);
        AnchorNode anchor = Dom.createAnchor();
        host.appendChild(anchor);

        List<String> outerFailed = new ArrayList<>();
        Snippet2<Throwable, Runnable> outerSnippet = (p, a, supErr, supReset) ->
                outerFailed.add(supErr.get().getMessage());
        Snippet2<Throwable, Runnable> innerSnippet = (p, a, supErr, supReset) -> {
            throw new IllegalStateException("fallback boom");
        };

        Owner root = Signal.createRoot(r -> Dom.mountBoundary(
                host,
                anchor,
                (p, a) -> Dom.mountBoundary(
                        p,
                        a,
                        (p2, a2) -> {
                            throw new IllegalStateException("inner boom");
                        },
                        (err, reset) -> {},
                        innerSnippet),
                null,
                outerSnippet
        ));
        Dom.flush();

        assertEquals(List.of("fallback boom"), outerFailed,
                "error inside inner failed snippet propagates to parent boundary without looping");
        root.dispose();
        Dom.flush();
    }

    private static void testSignalCreateSubscriberRefcountUpdateAndDeferredStop() {
        resetRuntime();
        AtomicInteger starts = new AtomicInteger();
        AtomicInteger stops = new AtomicInteger();
        AtomicReference<Runnable> updateRef = new AtomicReference<>();

        Runnable subscribe = Signal.createSubscriber(update -> {
            starts.incrementAndGet();
            updateRef.set(update);
            return stops::incrementAndGet;
        });

        // Untracked read must not start the external subscription.
        subscribe.run();
        assertEquals(0, starts.get(), "untracked read does not start subscription");

        State<Boolean> show = Signal.state(true);
        AtomicInteger runs = new AtomicInteger();
        Effect effect = Signal.renderEffect(() -> {
            if (Boolean.TRUE.equals(show.get())) {
                subscribe.run();
                runs.incrementAndGet();
            }
        });
        assertEquals(1, starts.get(), "starts on first tracked read");
        assertEquals(1, runs.get(), "effect initial run");
        assertTrue(updateRef.get() != null, "update callback supplied to start");

        updateRef.get().run();
        assertEquals(2, runs.get(), "external update bumps version and re-runs effect");
        assertEquals(1, starts.get(), "update does not restart subscription");
        assertEquals(0, stops.get(), "still active");

        show.set(false);
        assertEquals(2, runs.get(), "effect re-runs when branch turns off");
        assertEquals(1, stops.get(), "stop runs when last observer leaves");

        show.set(true);
        assertEquals(2, starts.get(), "restarts on next tracked read");
        assertEquals(3, runs.get(), "effect re-ran on show true");

        AtomicInteger runs2 = new AtomicInteger();
        AtomicReference<Effect> replacement = new AtomicReference<>();
        Signal.batch(() -> {
            effect.dispose();
            replacement.set(Signal.renderEffect(() -> {
                subscribe.run();
                runs2.incrementAndGet();
            }));
            assertEquals(1, stops.get(), "stop deferred while batch re-tracks");
        });
        assertEquals(2, starts.get(), "deferred stop avoids transient restart churn");
        assertEquals(1, stops.get(), "no extra stop for transient detach");
        assertEquals(1, runs2.get(), "replacement effect ran");
        replacement.get().dispose();
        assertEquals(2, stops.get(), "stop runs after replacement disposed");
    }

    private static void testResourceTelemetryReloadStaleCancellationAndErrorUnwrap() {
        resetRuntime();
        CompletableFuture<String>[] current = new CompletableFuture[1];
        Resource<String> resource = new Resource<>(() -> current[0]);

        assertTrue(!resource.loading(), "initially not loading");
        assertEquals(null, resource.data(), "initially no data");
        assertEquals(null, resource.error(), "initially no error");

        current[0] = new CompletableFuture<>();
        CompletableFuture<String> first = current[0];
        resource.reload();
        assertTrue(resource.loading(), "reload marks loading");
        first.complete("one");
        assertTrue(!resource.loading(), "completion clears loading");
        assertEquals("one", resource.data(), "data updated");
        assertEquals(null, resource.error(), "no error on success");

        // Stale request cancelled and ignored when superseded.
        current[0] = new CompletableFuture<>();
        CompletableFuture<String> stale = current[0];
        resource.reload();
        current[0] = new CompletableFuture<>();
        CompletableFuture<String> fresh = current[0];
        resource.reload();
        assertTrue(stale.isCancelled(), "superseded in-flight future cancelled");
        assertTrue(resource.loading(), "new request still loading");
        assertTrue(!stale.complete("stale"), "cancelled stale future cannot complete");
        fresh.complete("fresh");
        assertEquals("fresh", resource.data(), "fresh result applied");
        assertTrue(!resource.loading(), "loading cleared");

        // Failure unwraps CompletionException and keeps previous data.
        current[0] = new CompletableFuture<>();
        resource.reload();
        current[0].completeExceptionally(new IllegalStateException("boom"));
        assertTrue(!resource.loading(), "error clears loading");
        assertTrue(resource.error() instanceof IllegalStateException,
                "error unwraps CompletionException: " + resource.error());
        assertEquals("boom", resource.error().getMessage(), "error cause message");
        assertEquals("fresh", resource.data(), "previous data preserved on error");

        // Synchronous completed future clears error and loads immediately without pending state.
        current[0] = CompletableFuture.completedFuture("sync");
        resource.reload();
        assertTrue(!resource.loading(), "completed future not loading");
        assertEquals("sync", resource.data(), "sync completed data applied");
        assertEquals(null, resource.error(), "reload clears error");

        Resource<String> failing = new Resource<>(() -> {
            throw new IllegalStateException("loader boom");
        });
        failing.reload();
        assertTrue(!failing.loading(), "loader throw clears loading");
        assertTrue(failing.error() instanceof IllegalStateException, "loader throw captured");
        assertEquals("loader boom", failing.error().getMessage(), "loader error message");
    }

    // =========================================================================
    // Test Infrastructure: Recording Sink & Little-Endian Binary Command Decoder
    // =========================================================================

    private static RecordingSink resetRuntime() {
        RecordingSink sink = new RecordingSink();
        Dom.resetForTesting(sink);
        App.clearDispatcher();
        return sink;
    }

    private record DecodedCmd(byte opcode, int a1, int a2, int a3, String s1, String s2) {}

    private static final class RecordingSink implements dev.jui.ffi.CommandSink {
        private final List<byte[]> batches = new ArrayList<>();

        @Override
        public void flush(byte[] bytes, int length) {
            batches.add(Arrays.copyOf(bytes, length));
        }

        int flushCount() {
            return batches.size();
        }

        void clear() {
            batches.clear();
        }

        List<DecodedCmd> allCommands() {
            List<DecodedCmd> out = new ArrayList<>();
            for (byte[] batch : batches) {
                decodeBatch(batch, out);
            }
            return out;
        }

        List<DecodedCmd> commandsOfOpcode(byte opcode) {
            return allCommands().stream().filter(c -> c.opcode == opcode).toList();
        }

        private static void decodeBatch(byte[] b, List<DecodedCmd> out) {
            int p = 0;
            while (p < b.length) {
                byte op = b[p++];
                switch (op) {
                    case CommandBuffer.OP_CREATE_ELEMENT -> {
                        int id = readU32(b, p); p += 4;
                        int len = readU16(b, p); p += 2;
                        String tag = new String(b, p, len, StandardCharsets.UTF_8); p += len;
                        out.add(new DecodedCmd(op, id, 0, 0, tag, null));
                    }
                    case CommandBuffer.OP_CREATE_TEXT,
                         CommandBuffer.OP_SET_TEXT,
                         CommandBuffer.OP_SET_CLASS -> {
                        int id = readU32(b, p); p += 4;
                        int len = readU32(b, p); p += 4;
                        String s = new String(b, p, len, StandardCharsets.UTF_8); p += len;
                        out.add(new DecodedCmd(op, id, 0, 0, s, null));
                    }
                    case CommandBuffer.OP_REMOVE_NODE -> {
                        int id = readU32(b, p); p += 4;
                        out.add(new DecodedCmd(op, id, 0, 0, null, null));
                    }
                    case CommandBuffer.OP_APPEND_CHILD -> {
                        int parent = readU32(b, p); p += 4;
                        int child = readU32(b, p); p += 4;
                        out.add(new DecodedCmd(op, parent, child, 0, null, null));
                    }
                    case CommandBuffer.OP_INSERT_BEFORE -> {
                        int parent = readU32(b, p); p += 4;
                        int child = readU32(b, p); p += 4;
                        int anchor = readU32(b, p); p += 4;
                        out.add(new DecodedCmd(op, parent, child, anchor, null, null));
                    }
                    case CommandBuffer.OP_SET_ATTR -> {
                        int id = readU32(b, p); p += 4;
                        int kLen = readU16(b, p); p += 2;
                        String k = new String(b, p, kLen, StandardCharsets.UTF_8); p += kLen;
                        int vLen = readU32(b, p); p += 4;
                        String v = new String(b, p, vLen, StandardCharsets.UTF_8); p += vLen;
                        out.add(new DecodedCmd(op, id, 0, 0, k, v));
                    }
                    case CommandBuffer.OP_REGISTER_EVENT -> {
                        int id = readU32(b, p); p += 4;
                        int type = b[p++] & 0xFF;
                        int cbId = readU32(b, p); p += 4;
                        out.add(new DecodedCmd(op, id, type, cbId, null, null));
                    }
                    case CommandBuffer.OP_UNREGISTER_EVENT -> {
                        int id = readU32(b, p); p += 4;
                        int type = b[p++] & 0xFF;
                        out.add(new DecodedCmd(op, id, type, 0, null, null));
                    }
                    case CommandBuffer.OP_REGISTER_CSS_RULE -> {
                        int sLen = readU16(b, p); p += 2;
                        String sel = new String(b, p, sLen, StandardCharsets.UTF_8); p += sLen;
                        int pLen = readU32(b, p); p += 4;
                        String props = new String(b, p, pLen, StandardCharsets.UTF_8); p += pLen;
                        out.add(new DecodedCmd(op, 0, 0, 0, sel, props));
                    }
                    case CommandBuffer.OP_CREATE_ANCHOR -> {
                        int id = readU32(b, p); p += 4;
                        out.add(new DecodedCmd(op, id, 0, 0, null, null));
                    }
                    case CommandBuffer.OP_REMOVE_ATTR -> {
                        int id = readU32(b, p); p += 4;
                        int kLen = readU16(b, p); p += 2;
                        String k = new String(b, p, kLen, StandardCharsets.UTF_8); p += kLen;
                        out.add(new DecodedCmd(op, id, 0, 0, k, null));
                    }
                    case CommandBuffer.OP_CLEAR_CHILDREN -> {
                        int parent = readU32(b, p); p += 4;
                        out.add(new DecodedCmd(op, parent, 0, 0, null, null));
                    }
                    case CommandBuffer.OP_CLEAR_CSS_RULES -> out.add(new DecodedCmd(op, 0, 0, 0, null, null));
                    default -> throw new AssertionError("Unknown opcode: 0x" + Integer.toHexString(op & 0xFF));
                }
            }
        }

        private static int readU16(byte[] b, int p) {
            return (b[p] & 0xFF) | ((b[p + 1] & 0xFF) << 8);
        }

        private static int readU32(byte[] b, int p) {
            return (b[p] & 0xFF)
                    | ((b[p + 1] & 0xFF) << 8)
                    | ((b[p + 2] & 0xFF) << 16)
                    | ((b[p + 3] & 0xFF) << 24);
        }
    }

    private static void testDevSessionHotReloadAndErrorOverlay() {
        RecordingSink sink = resetRuntime();

        DevRunner.DevSession session = new DevRunner.DevSession();
        session.init(Dom.root(), null);

        State<Integer> v1State = Signal.state(10);
        AtomicInteger v1Effects = new AtomicInteger(0);
        int[] v1RootId = new int[1];

        session.mountComponent((parent, anchor) -> {
            Element root = Dom.createElement("div");
            root.onClick(() -> v1State.update(v -> v + 1));
            parent.insertBefore(root, anchor);
            v1RootId[0] = root.id();
            TextNode t = Dom.createText("");
            root.appendChild(t);
            Signal.effect(() -> {
                v1Effects.incrementAndGet();
                t.setText("v1=" + v1State.get());
            });
        });
        Dom.flush();

        assertEquals(1, session.generation(), "gen 1 mounted");
        assertEquals(1, v1Effects.get(), "v1 effect ran once");
        assertEquals(1, EventRegistry.registeredCount(), "v1 click handler registered");

        // Show compile error overlay without dropping app
        sink.clear();
        session.showError("App.jui:12: error: cannot find symbol\n  symbol: variable foo");
        Dom.flush();
        assertTrue(session.hasError(), "error overlay active");
        assertTrue(sink.commandsOfOpcode(CommandBuffer.OP_CREATE_ELEMENT).size() >= 3, "error banner rendered");
        assertTrue(
                sink.commandsOfOpcode(CommandBuffer.OP_SET_ATTR).stream().anyMatch(c -> "style".equals(c.s1())),
                "error overlay uses inline style attributes (preserved across CSS clear)"
        );

        // Hot-reload v2 component: must remove error overlay AND v1 DOM/effects/listeners cleanly
        sink.clear();
        int[] v2RootId = new int[1];
        session.mountComponent((parent, anchor) -> {
            Element root = Dom.createElement("div");
            parent.insertBefore(root, anchor);
            v2RootId[0] = root.id();
            root.appendChild(Dom.createText("v2 hello"));
        });
        Dom.flush();

        assertEquals(2, session.generation(), "gen 2 mounted");
        assertTrue(!session.hasError(), "error overlay cleared on reload");
        assertEquals(0, EventRegistry.registeredCount(), "v1 click handler cleaned up on reload");

        List<Integer> removed = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE)
                .stream()
                .map(DecodedCmd::a1)
                .toList();
        assertTrue(removed.contains(v1RootId[0]), "old v1 root DOM node removed");

        // Mutating v1State must NOT trigger disposed v1 effect
        sink.clear();
        v1State.set(99);
        assertEquals(1, v1Effects.get(), "disposed v1 effect did not re-run");
        assertEquals(0, sink.allCommands().size(), "no DOM commands from disposed v1 component");

        session.disposeAll();
        Dom.flush();
        List<Integer> finalRemoved = sink.commandsOfOpcode(CommandBuffer.OP_REMOVE_NODE)
                .stream()
                .map(DecodedCmd::a1)
                .toList();
        assertTrue(finalRemoved.contains(v2RootId[0]), "v2 root DOM node removed on disposeAll");
    }

    private static void testDevSessionReloadClearsCssRulesAcross20Generations() {
        RecordingSink sink = resetRuntime();
        ReloadStyleComponent.GENERATION.set(0);

        DevRunner.DevSession session = new DevRunner.DevSession();
        session.init(Dom.root(), null);

        Path classesDir;
        try {
            classesDir = Path.of(
                    RuntimeTest.class.getProtectionDomain().getCodeSource().getLocation().toURI()
            );
        } catch (Exception e) {
            throw new AssertionError("Could not locate test classes directory: " + e);
        }

        Map<String, String> activeRules = new HashMap<>();
        for (int gen = 1; gen <= 20; gen++) {
            sink.clear();
            session.reload(classesDir, "dev.jui.RuntimeTest$ReloadStyleComponent");
            Dom.flush();

            List<DecodedCmd> cmds = sink.allCommands();
            int removeIdx = -1;
            int clearIdx = -1;
            int registerIdx = -1;
            for (int i = 0; i < cmds.size(); i++) {
                DecodedCmd cmd = cmds.get(i);
                byte op = cmd.opcode();
                if (op == CommandBuffer.OP_REMOVE_NODE && removeIdx < 0) {
                    removeIdx = i;
                } else if (op == CommandBuffer.OP_CLEAR_CSS_RULES) {
                    if (clearIdx < 0) {
                        clearIdx = i;
                    }
                    activeRules.clear();
                } else if (op == CommandBuffer.OP_REGISTER_CSS_RULE) {
                    if (registerIdx < 0) {
                        registerIdx = i;
                    }
                    activeRules.put(cmd.s1(), cmd.s2());
                }
            }

            assertEquals(1, sink.commandsOfOpcode(CommandBuffer.OP_CLEAR_CSS_RULES).size(),
                    "gen #" + gen + " emits exactly one CLEAR_CSS_RULES");
            assertTrue(clearIdx >= 0, "gen #" + gen + " clear index present");
            if (gen > 1) {
                assertTrue(removeIdx >= 0 && removeIdx < clearIdx,
                        "gen #" + gen + " disposes old tree before clearing CSS rules");
            }
            assertTrue(registerIdx > clearIdx,
                    "gen #" + gen + " registers new scoped rules after CLEAR_CSS_RULES");
            assertEquals(2, activeRules.size(),
                    "gen #" + gen + " css rule set stays bounded to current generation");
            assertEquals(gen, session.generation(), "generation counter");
            assertTrue(!session.hasError(), "gen #" + gen + " mounted without error");
        }

        assertEquals(20, ReloadStyleComponent.GENERATION.get(), "component mounted 20 times");
        session.disposeAll();
        Dom.flush();
    }

    /** Test component loaded via {@link DevRunner.DevSession#reload} for CSS GC verification. */
    public static final class ReloadStyleComponent implements Component {
        static final AtomicInteger GENERATION = new AtomicInteger();

        @Override
        public void mount(Element parent, Node anchor) {
            int gen = GENERATION.incrementAndGet();
            String scope = "jui-h" + gen;
            Dom.registerCssRule(".card." + scope, "background-color: #181825;");
            Dom.registerCssRule(".card." + scope + ":hover", "background-color: #313244;");
            Element root = Dom.createElement("div");
            root.setClass("card " + scope);
            root.appendChild(Dom.createText("gen " + gen));
            parent.insertBefore(root, anchor);
        }
    }

    private static byte[] concat(byte[] a, byte[] b) {
        byte[] out = Arrays.copyOf(a, a.length + b.length);
        System.arraycopy(b, 0, out, a.length, b.length);
        return out;
    }

    private static void captureError(List<String> errors, String label, Runnable action) {
        try {
            action.run();
        } catch (Throwable t) {
            errors.add(label + ":" + t.getClass().getSimpleName() + ":" + t.getMessage());
        }
    }

    private static String lastSetText(RecordingSink sink) {
        List<DecodedCmd> texts = sink.commandsOfOpcode(CommandBuffer.OP_SET_TEXT);
        return texts.isEmpty() ? null : texts.get(texts.size() - 1).s1();
    }

    private static int subscriberCount(Object source) {
        try {
            java.lang.reflect.Field field = source.getClass().getDeclaredField("subscribers");
            field.setAccessible(true);
            return ((java.util.Set<?>) field.get(source)).size();
        } catch (ReflectiveOperationException e) {
            throw new AssertionError("failed reading subscribers", e);
        }
    }

    @SuppressWarnings("unchecked")
    private static <T extends Throwable> T assertThrows(Class<T> type, Runnable action, String msg) {
        try {
            action.run();
        } catch (Throwable t) {
            if (type.isInstance(t)) {
                return (T) t;
            }
            throw new AssertionError(
                    msg + " — expected " + type.getSimpleName() + " but got " + t.getClass().getSimpleName() + ": " + t.getMessage(),
                    t
            );
        }
        throw new AssertionError(msg + " — expected " + type.getSimpleName() + " but nothing was thrown");
    }

    private static void assertTrue(boolean cond, String msg) {
        if (!cond) {
            throw new AssertionError(msg);
        }
    }

    private static void assertEquals(Object expected, Object actual, String msg) {
        if (!Objects.equals(expected, actual)) {
            throw new AssertionError(msg + " — expected: <" + expected + "> but was: <" + actual + ">");
        }
    }

    private static void assertBytesEquals(byte[] expected, byte[] actual, String msg) {
        if (!Arrays.equals(expected, actual)) {
            throw new AssertionError(msg + " — expected: " + Arrays.toString(expected) + " but was: " + Arrays.toString(actual));
        }
    }
}
