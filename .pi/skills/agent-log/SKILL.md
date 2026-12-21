---
name: agent-log
description: Append short markdown notes to the project-wide shared log AGENT_LOG.md. Use when an agent has a finding, blocker, decision, or meaningful status update that other agents should know about.
---

# Agent log

One shared, append-only markdown file at the repo root: `AGENT_LOG.md`.
Entries are grouped under `## <UTC date>` headings, one `###` heading per entry:

```markdown
## 2026-12-21

### 20:04Z · finding · #21 · claude

Shadow cache duplicates LSP completion keys in `crates/jui-lsp/src/shadow.rs`;
keys should be interned per component owner.
```

Heading fields: `<UTC time> · <kind> · [#ticket · ]<agent>`.
`kind` is `status`, `finding`, `blocker`, or `decision`.

## Write an entry

```sh
.pi/skills/agent-log/scripts/log.sh [--ticket <id>] [--agent <name>] <kind> "<message>"
```

- Message is markdown: short paragraphs, bullets, and inline code are fine.
- For multi-line notes, read from stdin with `-`:

```sh
.pi/skills/agent-log/scripts/log.sh --ticket 21 finding - <<'EOF'
- `shadow.rs` duplicates completion keys
- fix belongs in the cache lookup
EOF
```

- `--agent` defaults to `$AGENT_NAME` or `agent`.
- The script adds the day heading if needed, wraps long lines at 100 columns,
  and refuses anything over 900 characters or 12 lines. If your note does not
  fit, it is too detailed for the log — put it in the ticket's `## Notes`.

## Restraint — do not spam

Log only things another agent or human would act on:

- `finding` — non-obvious discovery, root cause, gotcha in the codebase.
- `blocker` — something preventing progress; state what would unblock it.
- `decision` — a choice made that others should follow (e.g. an API contract).
- `status` — high-level milestone on a ticket, not every step.

Do not log: routine edits, test runs, repeated progress chatter, or lines
already obvious from the ticket's `## Notes`. At most a few entries per work
item. If you are unsure whether it is worth logging, it is not.

Never rewrite or reorder existing entries. `AGENT_LOG.md` is append-only.
