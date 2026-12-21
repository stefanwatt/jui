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
