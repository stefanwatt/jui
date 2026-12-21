#!/usr/bin/env bash
# Ticket manager for the local file-based ticketing system.
# Usage:
#   ticket.sh new <XS|S|M|L|XL> "<Title>" ["<Description>"]   # create in backlog/
#   ticket.sh move <id|file> <backlog|in-progress|code-review|done> [--force]
#   ticket.sh list [column]
#   ticket.sh show <id>
#   ticket.sh path <id>
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
TICKETS="$ROOT/tickets"
COLUMNS=(backlog in-progress code-review done)

die() { echo "ticket.sh: $*" >&2; exit 1; }

usage() { sed -n '3,8p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }

find_ticket() {
  local key="$1" f
  for col in "${COLUMNS[@]}"; do
    for f in "$TICKETS/$col"/*.md; do
      [ -e "$f" ] || continue
      local base; base="$(basename "$f")"
      if [ "$base" = "$key" ] || [ "${base%%_*}" = "$key" ]; then
        echo "$f"; return 0
      fi
    done
  done
  return 1
}

next_id() {
  local max=0 n
  for f in "$TICKETS"/*/*.md; do
    [ -e "$f" ] || continue
    n="$(basename "$f")"; n="${n%%_*}"
    [[ "$n" =~ ^[0-9]+$ ]] || continue
    [ "$n" -gt "$max" ] && max="$n"
  done
  echo $((max + 1))
}

slugify() {
  echo "$1" | tr '[:upper:]' '[:lower:]' \
    | sed -E 's/[^a-z0-9]+/-/g; s/^-+//; s/-+$//'
}

cmd_new() {
  local size="${1:-}" title="${2:-}" desc="${3:-}"
  [ -n "$size" ] && [ -n "$title" ] || die "new: size and title required"
  case "$size" in XS|S|M|L|XL) ;; *) die "size must be one of XS S M L XL";; esac
  local id slug file
  id="$(next_id)"
  slug="$(slugify "$title")"
  [ -n "$slug" ] || die "could not derive a slug from title"
  file="$TICKETS/backlog/${id}_${slug}.md"
  [ -e "$file" ] && die "already exists: $file"
  {
    echo "# $title"
    echo
    echo "**Size:** $size"
    echo
    echo "## Description"
    echo
    if [ -n "$desc" ]; then echo "$desc"; else echo "TODO: describe what done means."; fi
    echo
    echo "## Notes"
    echo
  } > "$file"
  echo "$file"
}

cmd_move() {
  local key="${1:-}" target="${2:-}" force="${3:-}"
  [ -n "$key" ] && [ -n "$target" ] || die "move: ticket and target column required"
  case " ${COLUMNS[*]} " in *" $target "*) ;; *) die "unknown column: $target";; esac
  local src; src="$(find_ticket "$key")" || die "no ticket matching '$key'"
  local base; base="$(basename "$src")"
  local srccol; srccol="$(basename "$(dirname "$src")")"
  [ "$srccol" = "$target" ] && { echo "already in $target: $src"; return 0; }

  if [ "$target" = "in-progress" ] && [ "$force" != "--force" ]; then
    local existing
    existing="$(find "$TICKETS/in-progress" -maxdepth 1 -name '*.md' ! -name "$base" | head -1 || true)"
    if [ -n "$existing" ]; then
      die "another ticket is already in-progress ($(basename "$existing")). Finish or move it first, or pass --force."
    fi
  fi

  if [ "$target" = "done" ] && [ "$force" != "--force" ]; then
    die "agents must not move tickets to done/ (leave in code-review/ for human acceptance; pass --force only when explicitly instructed)."
  fi

  local dst="$TICKETS/$target/$base"
  [ -e "$dst" ] && die "destination exists: $dst"
  mv "$src" "$dst"
  echo "$dst"
}

cmd_list() {
  local col="${1:-}" f found=0
  local cols=("${COLUMNS[@]}")
  [ -n "$col" ] && { case " ${COLUMNS[*]} " in *" $col "*) ;; *) die "unknown column: $col";; esac; cols=("$col"); }
  for c in "${cols[@]}"; do
    echo "== $c =="
    for f in "$TICKETS/$c"/*.md; do
      [ -e "$f" ] || continue
      found=1
      local base; base="$(basename "$f")"
      local title; title="$(head -1 "$f" | sed -E 's/^# *//')"
      local size; size="$(grep -m1 -oE '\*\*Size:\*\* *[A-Z]+' "$f" | awk '{print $NF}' || true)"
      printf '  %-40s %-4s %s\n' "$base" "${size:--}" "$title"
    done
  done
  [ "$found" = 1 ] || echo "  (no tickets)"
}

cmd_show() {
  local f; f="$(find_ticket "${1:-}")" || die "no ticket matching '${1:-}'"
  cat "$f"
}

cmd_path() {
  local f; f="$(find_ticket "${1:-}")" || die "no ticket matching '${1:-}'"
  echo "$f"
}

sub="${1:-}"; shift || true
case "$sub" in
  new)   cmd_new "$@" ;;
  move)  cmd_move "$@" ;;
  list)  cmd_list "$@" ;;
  show)  cmd_show "$@" ;;
  path)  cmd_path "$@" ;;
  -h|--help|help|"") usage ;;
  *) die "unknown subcommand: $sub (try --help)" ;;
esac
