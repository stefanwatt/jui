#!/usr/bin/env bash
# Append one markdown entry to the project-wide agent log (AGENT_LOG.md).
# Usage:
#   log.sh [--ticket <id>] [--agent <name>] <kind> <message...>
#   log.sh [--ticket <id>] [--agent <name>] <kind> -   < message from stdin
# kinds: status | finding | blocker | decision
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
LOG="$ROOT/AGENT_LOG.md"
MAX_CHARS=900
WRAP=100
MAX_LINES=12

usage() { sed -n '3,6p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }
die() { echo "log.sh: $*" >&2; exit 1; }

ticket=""; agent="${AGENT_NAME:-agent}"
while [ $# -gt 0 ]; do
  case "$1" in
    --ticket|-t) ticket="${2:-}"; shift 2 ;;
    --agent|-a)  agent="${2:-}"; shift 2 ;;
    -h|--help)   usage; exit 0 ;;
    --) shift; break ;;
    -*) die "unknown option: $1" ;;
    *) break ;;
  esac
done

kind="${1:-}"; shift || true
case "$kind" in
  status|finding|blocker|decision) ;;
  "") usage; exit 1 ;;
  *) die "kind must be one of: status finding blocker decision" ;;
esac
[ -n "$ticket" ] && ticket="#${ticket#\#}"

# Message from remaining args, or stdin when the argument is "-".
raw=""
if [ "${1:-}" = "-" ]; then
  raw="$(cat)"
elif [ $# -gt 0 ]; then
  raw="$*"
fi
[ -n "${raw//[[:space:]]/}" ] || { usage; exit 1; }

# Trim leading/trailing blank lines.
raw="$(printf '%s\n' "$raw" | sed -e '/./,$!d' | tac | sed -e '/./,$!d' | tac)"

chars=${#raw}
if [ "$chars" -gt "$MAX_CHARS" ]; then
  die "message too long (${chars} chars, max ${MAX_CHARS}). Keep it to a few sentences; put detail in the ticket's Notes or a file."
fi
lines=$(printf '%s\n' "$raw" | wc -l | tr -d ' ')
if [ "$lines" -gt "$MAX_LINES" ]; then
  die "message too long (${lines} lines, max ${MAX_LINES}). Keep it to a few sentences; put detail in the ticket's Notes or a file."
fi

# Fold long lines to WRAP columns, preserving paragraph breaks and headings.
folded="$(printf '%s\n' "$raw" | awk -v w="$WRAP" '
  /^#/ { print; next }
  /^[[:space:]]*$/ { print ""; next }
  {
    line = $0
    while (length(line) > w) {
      cut = w
      while (cut > w/2 && substr(line, cut, 1) != " ") cut--
      if (cut <= w/2) { print line; line = ""; break }
      print substr(line, 1, cut - 1)
      line = substr(line, cut + 1)
    }
    if (length(line) > 0) print line
  }')"

day="$(date -u +%Y-%m-%d)"
time="$(date -u +%H:%MZ)"

if [ ! -f "$LOG" ]; then
  printf '# Agent Log\n\nAppend-only; newest entries at the bottom. Entries are grouped by\nUTC day and headed by `### <time> · <kind> · [#ticket · ]<agent>`.\nKeep notes short and concrete.\n\n' > "$LOG"
fi

# Keep a blank line between the previous content and the next heading.
if [ -s "$LOG" ] && [ -n "$(tail -n 1 "$LOG")" ]; then
  printf '\n' >> "$LOG"
fi

# Add a day heading when the current UTC day has no section yet.
if ! grep -qx "## $day" "$LOG"; then
  printf '## %s\n\n' "$day" >> "$LOG"
fi

if [ -n "$ticket" ]; then
  printf '### %s · %s · %s · %s\n\n' "$time" "$kind" "$ticket" "$agent" >> "$LOG"
else
  printf '### %s · %s · %s\n\n' "$time" "$kind" "$agent" >> "$LOG"
fi
printf '%s\n\n' "$folded" >> "$LOG"

tail -n $(( $(printf '%s\n' "$folded" | wc -l | tr -d ' ') + 4 )) "$LOG"
