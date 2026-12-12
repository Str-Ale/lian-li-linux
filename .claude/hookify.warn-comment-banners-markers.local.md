---
name: warn-comment-banners-markers
enabled: true
event: file
action: warn
conditions:
  - field: file_path
    operator: regex_match
    pattern: \.(rs|ts|tsx|vue|js|mjs|cjs)$
  - field: content
    operator: regex_match
    pattern: (?m)(//|/\*|<!--)\s*([=\-*~#_]{4,}|[─━═]{3,})|(//|/\*|<!--|^\s*\*)[^\n]*?(\b(TODO|FIXME|XXX|HACK)\b|\b(issue|pr|bug|see|fixes|closes|ref)\s*#\d+)
---

**Decorative banner or issue marker in a comment.**

AGENTS.md: comments are plain text, with no decorative symbols, banners, diagrams, issue markers or changelog-style history. Add a comment only when code stays hard to understand after simplification, and keep it to why the code exists or which invariant it preserves.

This also fires when the edited region already contains such a comment. AGENTS.md asks you to remove stale, redundant or decorative comments in regions you edit, while keeping protocol facts, unsafe invariants and hardware timing notes.
