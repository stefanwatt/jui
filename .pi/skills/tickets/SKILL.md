---
name: tickets
description: Manage the repository's local markdown ticketing system in tickets/. Use when creating a ticket, moving a ticket between backlog/in-progress/code-review/done, listing or inspecting tickets, or starting/finishing work on a task.
---

# Ticketing

Tickets live as one markdown file per ticket in four status directories under
`tickets/` at the repo root:

```
tickets/backlog/  tickets/in-progress/  tickets/code-review/  tickets/done/
```

Status = which directory the file is in. Never rename a ticket file when moving
it; ids and slugs are permanent.

## Use the script

Run scripts relative to this skill's directory (`.pi/skills/tickets/`):

```sh
.pi/skills/tickets/scripts/ticket.sh new <size> "<Title>" ["<Description>"]
.pi/skills/tickets/scripts/ticket.sh move <id|file> <column>
.pi/skills/tickets/scripts/ticket.sh list [column]
.pi/skills/tickets/scripts/ticket.sh show <id>
.pi/skills/tickets/scripts/ticket.sh path <id>
```

- `new` picks the next free numeric id, slugifies the title into
  `<id>_<slug>.md`, and writes the file into `tickets/backlog/`.
- `size` is one of `XS`, `S`, `M`, `L`, `XL`.
- `move` moves the ticket to the target column and prints the new path.

## Workflow

1. Starting work or dispatching a subagent: `ticket.sh move <id> in-progress`
   (create one first if none exists) **before** editing code.
2. Update the ticket's `## Notes` section with what you changed and what remains.
3. Finishing implementation and tests pass: `ticket.sh move <id> code-review`.
4. After review, merge, and full test verification: `ticket.sh move <id> done`.

## Rules

- Multiple tickets may be `in-progress` concurrently when parallel subagents are
  dispatched to separate tickets.
- Do not renumber ids, rename slugs, or delete tickets. `done/` is history.
- Keep `.gitkeep` files in the column directories.
- If the script cannot be run, edit and `mv` files manually following the same
  naming and format rules.
