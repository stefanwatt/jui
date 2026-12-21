# AGENTS.md

Operating instructions for agents working in the **jui** repository.

## Project layout (quick reference)

- `crates/` — Rust workspace (`jui-cli`, `jui-compiler`, `jui-lsp`, …)
- `examples/` — sample `.jui` apps
- `java/` — Java runtime
- `tree-sitter-jui/` — grammar
- `SPEC.md` — language/spec reference
- `tickets/` — local file-based ticketing system (see below)
- `AGENT_LOG.md` — shared append-only agent log (see below)
- `.pi/skills/` — project skills: `tickets` and `agent-log`

Build/test with `cargo test`; grammar tests with `cargo test` in `tree-sitter-jui`.

---

## Ticketing system

Work is tracked as **plain markdown files in four status directories**.
Status is the directory a ticket lives in — there is no database, no server, no
CLI. Everything is edited and moved with normal file tools.

```
tickets/
  backlog/       # not started, unscheduled
  in-progress/   # actively being worked on
  code-review/   # implementation done, waiting for review
  done/          # finished and verified
```

Each directory contains a `.gitkeep` so empty columns stay in git. Do not delete
those files.

### Ticket files

One markdown file per ticket, named:

```
<id>_<kebab-case-title>.md
```

- `<id>` — incrementing integer, unique across **all** columns. Take `max(existing ids) + 1`.
- `<title>` — lowercase, words separated by `-`, no spaces or special characters.

Examples:

```
tickets/backlog/21_refactor-frontend.md
tickets/in-progress/22_fix-lsp-completion.md
tickets/code-review/23_add-shadow-cache.md
tickets/done/20_bootstrap-tickets.md
```

### File format

```markdown
# Refactor frontend

**Size:** M

## Description

The frontend code in `examples/counter` duplicates state handling. Extract a
shared model layer and update all components to use it.

## Notes

Optional: decisions, links, blockers, review comments.
```

Required fields:

- **Title** — the `# Heading`, short imperative summary.
- **Description** — what "done" means, enough context to start without asking.
- **Size** — t-shirt estimate: `XS`, `S`, `M`, `L`, or `XL`.

Optional: `## Notes` for progress, decisions, review feedback.

### Operations

Prefer the `tickets` skill's script (`.pi/skills/tickets/scripts/ticket.sh`) —
load the `tickets` skill for details. Manual file edits/moves following the same
rules are fine if the script cannot be run.

```sh
.pi/skills/tickets/scripts/ticket.sh new M "Refactor frontend" "Extract a shared model layer."
.pi/skills/tickets/scripts/ticket.sh move 21 in-progress
.pi/skills/tickets/scripts/ticket.sh list [column]
.pi/skills/tickets/scripts/ticket.sh show 21
.pi/skills/tickets/scripts/ticket.sh path 21
```

**Create a ticket** — `ticket.sh new`, which picks the next id and writes
`tickets/backlog/<id>_<slug>.md`.

**Change status** — `ticket.sh move <id> <column>`. Under the hood it is just
`mv` to the target directory; the filename never changes:

```sh
mv tickets/backlog/21_refactor-frontend.md tickets/in-progress/
```

**Complete a ticket** — move to `tickets/done/`. Do not delete tickets; `done/`
is the history.

**Update a ticket** — edit the file in place. Append to `## Notes` rather than
rewriting history. Never renumber ids or rename slugs once created.

### Rules for agents

- Read `tickets/in-progress/` and `tickets/code-review/` at the start of a task
  to avoid duplicate or conflicting work.
- Only one ticket may be `in-progress` per agent at a time. When you start work,
  move its ticket from `backlog/` to `in-progress/` **before** editing code.
  The script enforces this (one `in-progress` file total) unless `--force`.
- When the implementation is complete and tests pass, move the ticket to
  `code-review/` and list what changed in `## Notes`.
- Do not move a ticket to `done/` yourself unless the task explicitly says the
  work is accepted; otherwise leave it in `code-review/` for a human.
- Any non-trivial code change should have a ticket. If one doesn't exist, create
  it in `backlog/` (or `in-progress/` if you're starting immediately) with a
  realistic size estimate.
- Sizes are relative: `XS` < 1h, `S` ~ half day, `M` ~ 1 day, `L` ~ few days,
  `XL` should probably be split.

### Current tickets

See `tickets/*/` for the live state — that is the source of truth.

---

## Agent log

A single shared, append-only markdown log at the repo root: **`AGENT_LOG.md`**.
Use it to share findings, blockers, decisions, and high-level status updates
with other agents and humans. Entries sit under `## <date>` headings:

```markdown
## 2026-12-21

### 20:04Z · finding · #21 · claude

Shadow cache duplicates LSP completion keys in `shadow.rs`; intern them per owner.
```

Heading fields: `<UTC time> · <kind> · [#ticket · ]<agent>`. `kind` is `status`,
`finding`, `blocker`, or `decision`.

Write entries with the `agent-log` skill's script:

```sh
.pi/skills/agent-log/scripts/log.sh [--ticket <id>] [--agent <name>] <kind> "<message>"
```

Messages are short markdown notes (paragraphs, bullets, inline code); the script
wraps at 100 columns and rejects anything over 900 chars or 12 lines. If it
doesn't fit, it belongs in the ticket's `## Notes` instead.

### Don't spam it

Log only what another agent or human would act on — a non-obvious finding, a
real blocker, a decision others must follow, or a milestone on a ticket. Do
**not** log routine edits, test runs, repeated progress chatter, or anything
already captured in the ticket's `## Notes`. A few entries per work item at
most. Never edit or reorder existing entries.
