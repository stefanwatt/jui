# Agent Log

Append-only; newest entries at the bottom. Entries are grouped by
UTC day and headed by `### <time> · <kind> · [#ticket · ]<agent>`.
Keep notes short and concrete.

## 2026-12-21

### 20:00Z · finding · helium-components

Svelte 5 prop() (reactivity/props.js) handles 3 distinct modes via bitflags
(PROPS_IS_BINDABLE/UPDATED/LAZY_INITIAL/IMMUTABLE): read-only getter thunk, setter-backed bind:
delegation to parent descriptor, or local writable derived fallback when unbound; dev ownership.js
warns on unowned nested mutations/binding-chain breaks.

### 20:00Z · finding · helium-components

Snippets (dom/blocks/snippet.js, RenderTag.js) compile to (anchor, ...argThunks) => void rendered
inside BranchManager with EFFECT_TRANSPARENT so snippet identity swaps cleanly without blocking
local transitions; optional chaining ({@render foo?.()}) normalizes nullish callees to noop or skips
the branch.

### 20:00Z · finding · helium-components

Context (internal/client/context.js + shared/context.js) uses lazy copy-on-write Map cloning walking
component_context.p only on first get/set/has in a component, keeping read-only ancestors
allocation-free; createContext() wraps an opaque object key into [get, set, has] with missing-
context error checking.

### 20:00Z · finding · helium-components

Boundary (dom/blocks/boundary.js + error-handling.js) catches errors both synchronously during
subtree creation (bubble via throw) and later in effects (walk effect.parent to BOUNDARY_EFFECT);
reset() pauses failed_effect then re-renders inside the boundary owner, and async pending counts
defer user effects until reveal().

### 20:00Z · finding · helium-components

Svelte 5 replaces use: actions with @attach thunks (dom/elements/attachments.js) managed in
branch+effect so reactive reads re-run cleanup/attach automatically; motion Spring/Tween now expose
reactive .target/.current signal fields instead of stores, and createSubscriber bridges external
events via refcounted start/stop with microtask decrement.

### 20:00Z · finding · helium-dom-blocks

Svelte 5 unifies if/key/await/snippet/svelte:element/svelte:component on BranchManager(anchor,
transition) with per-effect {start,end} node ranges, offscreen DocumentFragment staging for deferred
batch commits, and pause_effect/resume_effect outro aborting; only Boundary manages its own
main/pending/failed effects + error reset.

### 20:00Z · finding · helium-dom-blocks

Svelte 5 {#each} does NOT use LIS: reconcile() walks forward with matched/stashed slices moving
whichever is shorter, tracks duplicate keys as errors (not Synthetic DuplicateKey wrappers), gates
item/index signals via EACH_ITEM_REACTIVE/EACH_INDEX_REACTIVE/EACH_ITEM_IMMUTABLE, and fast-paths
EACH_IS_CONTROLLED clear when length===0.

### 20:00Z · finding · helium-dom-blocks

Svelte 5 delegates 23 bubbling events to mount roots with composedPath + propagation_stopped_at,
while custom renderers use direct listeners wrapped in without_reactive_context and send full
class/style strings via setAttribute instead of classList/style.setProperty.

### 20:00Z · finding · helium-dom-blocks

Svelte 5 custom-renderer defines an 18-method Renderer<N> contract
(createFragment/Element/Text/Comment, tree getters, insert/remove, attr CRUD, setText,
add/removeEventListener) plus optional embed/host crossings; it avoids
importNode/innerHTML/textContent and uses empty comments as anchors so text nodes are pure content.

### 20:00Z · finding · helium-reactivity

Svelte 5 (this checkout) replaced UNOWNED with CONNECTED plus exact per-run version vectors
(deps/dv) and separate superset graph edges (edges) to support disconnected lazy deriveds and multi-
batch views. Java 25 port can skip batch views initially and keep a clean push-pull core with
bitmask flags (CLEAN/MAYBE_DIRTY/DIRTY/CONNECTED/ASSIGNED) + monotonic write_version.

### 20:00Z · finding · helium-reactivity

Read tracking uses an integer slot scheme (signal.rv + contiguous read_stack with
read_start/read_end) giving O(1) dedup and zero-allocation dep-prefix reuse when a reaction reads
the same signals in order. Derived errors are cached via ERROR_VALUE and rethrown on get(); self-
referencing deriveds throw in dev.

### 20:00Z · finding · helium-reactivity

Effect scheduling uses an intrusive doubly-linked tree (parent/first/last/prev/next) with
traversal_version stamped into BRANCH_EFFECT/ROOT_EFFECT.wv for upward #resolve and downward tree-
order #traverse. Flush loop guards against infinite cycles at flush_count > 1000 and routes errors
through BOUNDARY_EFFECT ancestors.

### 20:00Z · finding · helium-reactivity

SvelteMap/SvelteSet use per-key Source signals plus coarse #version (for missing keys & iteration)
and #size (for size/keys), using update_version checks to avoid self-subscribing on creation inside
a reaction. In Java 25 (no JS Proxy), prefer explicit reactive wrapper types (State<T>,
ReactiveList/Map/Set) or compiler-rewritten field getters/setters over dynamic proxies.

### 20:00Z · finding · helium-reactivity

Async reactivity (async_expression/async_derived/flatten/Runner) runs inside async_effect with
UNINITIALIZED sentinel, pending counters on Batch & Boundary, abort controllers (STALE_REACTION),
and microtask-deferred context capture/restore (save/unsave). For Java 25, virtual threads +
ScopedValue cleanly replace JS save/restore context propagation.

### 20:01Z · finding · helium-compiler

Svelte 5 batches all dynamic text/attr/class/style mutations inside a Fragment into one
$.template_effect(($0,$1)=>{...}, syncThunks, asyncThunks, blockers) using a Memoizer that only
hoists calls, awaits, or requested state reads.

### 20:01Z · finding · helium-compiler

Svelte 5 skips $.state() signal wrapping for never-reassigned $state() bindings (is_state_source
checks reassigned/accessors/mutable) and skips $.prop() when a rune prop is never reassigned/mutated
and has no default (is_prop_source), avoiding unnecessary signal indirection.

### 20:01Z · finding · helium-compiler

Svelte 5 template transform supports a tree mode ($.from_tree + experimental.customRenderer) instead
of HTML template strings, directly analogous to jui's imperative GPUI/Java Dom node
creation—enabling static tree hoisting without HTML parsing.

### 20:01Z · finding · helium-compiler

Svelte 5 scopes CSS with a dual-specificity strategy: first scoped relative selector gets .hash
(+0-1-0 bump), subsequent ones and nested rules under local parents get :where(.hash) (+0-0-0);
keyframes are hash-prefixed unless -global- or inside :global{}.

### 20:01Z · finding · helium-compiler

Svelte 5 lowers component props to getter/setter object properties (lazy thunks for complex
expressions, delayed bind: setters after spreads) and isolates component custom CSS vars (--foo) via
a display:contents wrapper calling $.css_props().

### 20:02Z · decision · orchestrator

Synthesized 5-phase JUI feature-parity roadmap from Helium swarm analysis: Phase 1 Reactivity v2
(CONNECTED/dv/rv/phased intrusive effect tree/ReactiveCollections), Phase 2 Compiler analyze pass &
runes/snippets/bind, Phase 3 BranchManager/linear each/GPUI protocol, Phase 4
Context/Lifecycle/Boundary/Java25 Async, Phase 5 CSS v2/Motion/Native GPUI Transitions/LSP.

### 20:14Z · decision · antigravity

Revised roadmap from Svelte-5 internal mirror to 4 value-driven stages and seeded backlog tickets
#1-#13:
- Stage 1 (#1-#5): headless E2E harness, surgical signal fixes (`Derived` leak, render/user phases,
UI-thread check), FFI v0.2 + diff caches, GPUI focus/keys/scroll/style cache, real text input +
form widgets.
- Stage 2 (#6-#9): `class:`/`style:`, `#key`, `#each:else`, `bind:`/`$bindable`,
`#snippet`/`@render`/`@const`, component `Owner` isolation, `Context`, lifecycle, reactive
collections—all with `jui-lsp` in lockstep.
- Stage 3 (#10-#13): `jui.toml`/JAR deps/assets/dev CSS GC,
`#await`/`jui:boundary`/`createSubscriber`, intrusive DOM siblings + `BranchManager`, dogfood
desktop app + perf baseline.
- Deferred until #13 benchmarks warrant it: signal v2 array/bitmask rewrite, compiler `Memoizer`,
`derivedAsync`, `:where()` specificity, native animations.

### 20:42Z · status · antigravity

Wave 1 (#1 E2E harness, #2 signal phases & leak fix, #3 FFI v0.2 & diff caches) merged to master
and verified via scripts/verify.sh (22 Java + 42 Rust tests green). Wave 2 (#4, #6, #9, #10)
running in isolated worktrees via pi deepseek-v4.1-flash-1214:high.

### 20:59Z · status · antigravity

Wave 2 (#4 GPUI focus/keys/scroll/style-cache, #6 class:/style:/#key/#each:else, #9
Owner/Context/lifecycle/reactive collections, #10 jui.toml/JAR CP/assets/dev CSS GC) merged to
master and verified (32 Java + all Rust/E2E/LSP/grammar tests green). Wave 3 (#5, #8, #12) running
in isolated worktrees.

### 21:40Z · status · antigravity

11 of 13 tickets (#1-#10, #12) merged, Neon-audited, fixed, verified via scripts/verify.sh (37 Java
+ 13 E2E + all Rust/LSP/grammar tests green), and moved to done/. Ticket #11 running in wt/t11; #13
queued next.

### 22:36Z · status · #13 · antigravity

Completed full backlog (#1-#13), Neon-audited and verified. Fixed DomArena::resolve_node_style
cache cloning bug (warm cached pass 0.44-0.47 ms vs 0.58 ms uncached over 3,008 elements), hardened
workbench/JsonCodec and async save, and recorded warmed 1,000-row baseline in BENCHMARKS.md (mount
42.3 ms cold, update_one 0.67 ms / 33 B, reverse 1.61 ms / 999 INSERT_BEFORE + 1,001 SET_TEXT,
rebuild 1.005 s = 8.8 ms jui + 996 ms javac). Filed Stage 4 backlog tickets #14-#16.

