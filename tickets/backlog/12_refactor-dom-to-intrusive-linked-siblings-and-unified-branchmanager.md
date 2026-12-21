# Refactor DOM to intrusive linked siblings and unified BranchManager

**Size:** M

## Description

Right now `dev.jui.dom.Dom` tracks children in `Element.children` (`ArrayList<Node>`), uses `MountRegion.collectLiveNodes` (recursive list rebuilding), and reconciles `{#each}` via `ArrayList.indexOf` ($O(n^2)$). Furthermore, `mountIf`, `mountKey`, `mountAwait`, and `mountRender` each duplicate branch-swapping boilerplate.

Cleanly consolidate branch management and eliminate $O(n^2)$ Java DOM sibling lookups.

### Scope

1. **Intrusive doubly-linked sibling pointers on `Node` (`Node.java`, `Element.java`, `Dom.java`)**:
   - Replace `Element.children` (`ArrayList<Node>`) with:
     - On `Node`: `Element parent`, `Node prevSibling`, `Node nextSibling`.
     - On `Element`: `Node firstChild`, `Node lastChild`.
   - `appendChild`, `insertBefore`, `moveBefore`, `remove`, and `isImmediatelyBefore(parent, node, anchor)` all become $O(1)$ pointer checks/updates (`node.nextSibling == anchor`!).
   - Preserve exact cleanup behavior in `Element.markRemovedAndCleanupSubtree()`.
2. **Unified `BranchManager<K>` (`dev.jui.dom.BranchManager`)**:
   - Manage keyed/tagged exclusive branches mounted before a trailing `AnchorNode`.
   - Use a stable leading `AnchorNode` per branch (or tracked `(startAnchor, endAnchor)` pair) so even when a branch's first child is an empty nested `{#if}` or `{#each}`, removing or moving the branch's DOM range is an $O(1)$-setup contiguous sibling walk with zero `MountRegion.collectLiveNodes` recursion and zero fragile mutable `start` pointers!
   - Power `Dom.mountIf`, `Dom.mountKey`, `Dom.mountAwait`, and `Dom.mountRender` through `BranchManager`.
3. **Linear-time `{#each}` reconciliation (`Dom.mountEach`)**:
   - Represent each item entry with its own `(startNode, endNode)` range (or per-item start anchor) and doubly-linked entry order.
   - Replace back-to-front `ArrayList.indexOf` reordering with Svelte 5's forward `matched` / `stashed` run-length move heuristic (moving the shorter contiguous block).
   - Fast-path clearing an empty list when the `{#each}` is the sole child of its parent element using `OP_CLEAR_CHILDREN` (from #3) when safe, or clean range removal otherwise.
   - Benchmark Rust `DomArena::apply_command` (`InsertBefore` on `Vec<u32>`) with 1,000-item reorders and document whether Rust-side indexing needs an optimization or is already sub-millisecond.

### Acceptance Criteria

- All existing `RuntimeTest` control-flow tests (including nested same-parent `{#if}` / `{#each}` fragments, empty branches, reversals, shuffles, insertions, deletions) pass with zero leaked nodes or event handlers.
- New stress test: reversing, shuffling, inserting, and deleting 1,000 keyed items in `Dom.mountEach` completes cleanly and emits minimal `INSERT_BEFORE` commands, matching exact expected child order in `jui_gpui::dom::DomArena`.
- `MountRegion` is retired or reduced to root `mountTracked` only.

## Notes

- Depends on #3 (`AnchorNode`, `OP_CLEAR_CHILDREN`) and #6 (`#key`, `#each}{:else}`).
- Keep the design simple and clean—do NOT add transition `pauseEffect`/`resumeEffect` hooks unless transitions are actively being built.

### Implementation (code-review)

- Refactored `dev.jui.dom` to intrusive doubly-linked sibling pointers on `Node` (`parent`, `prevSibling`, `nextSibling`) and `Element` (`firstChild`, `lastChild`); `appendChild`, `insertBefore`, `moveBefore`, `remove`, and `isImmediatelyBefore` are pointer-only `O(1)` updates with no `ArrayList.indexOf`, preserving `Element.markRemovedAndCleanupSubtree()` recursive event/subtree cleanup.
- Added unified `dev.jui.dom.BranchManager<K>` with stable internal `(startAnchor, endAnchor)` ranges and contiguous `clearRangeContent`/`moveRangeBefore` walks. `Dom.mountIf`, `Dom.mountKey`, and `{#each}{:else}` now use it. `MountRegion` is reduced to root `mountTracked` only (no `collectLiveNodes`). (`mountAwait`/`mountRender` are not present in the runtime yet; they arrive with #11/#8 and can use `BranchManager` directly.)
- `Dom.mountEach` now stores per-entry `(startAnchor, endAnchor)` ranges and doubly-linked entry order, mounts new entries forward, and reconciles with the forward `matched`/`stashed` run-length heuristic moving the shorter contiguous block. Sole-child empty-list transitions use `OP_CLEAR_CHILDREN` + trailing-anchor recreation; other cases do clean range removal.
- Tests: `RuntimeTest` 1,000-item reverse/shuffle/insert/delete stress test (zero remounts, exact command counts, native-order replay, handler cleanup), sole-child `CLEAR_CHILDREN` coverage, and `BranchManager` range move/dispose test; Rust E2E 1,000-item `#each` stress verifying exact `jui_gpui::dom::DomArena` order and minimal `INSERT_BEFORE` counts; Rust `DomArena` 1,000-item reorder benchmark.
- Benchmark (`cargo test --release -p jui-gpui dom_arena_1000_item_reorder_and_benchmark -- --nocapture`): 999 `InsertBefore` commands on a 1,000-child `Vec<u32>` = 378 µs (reverse pass) / 406 µs (restore pass), already sub-millisecond; debug build ~7.6 ms/pass. No Rust-side indexing optimization needed at 1,000 items (`Vec` scan/insert remains `O(n)` per command, acceptable at this scale).
- Verification: `./scripts/verify.sh` passed with 0 failures (RuntimeTest 34/34; all Rust workspace/compiler/LSP/E2E suites passed).
