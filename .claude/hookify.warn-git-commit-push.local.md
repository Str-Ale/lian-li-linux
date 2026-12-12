---
name: warn-git-commit-push
enabled: true
event: bash
action: warn
pattern: \bgit\s+(-c\s+\S+\s+)*(commit|push)\b|\bgh\s+pr\s+(create|edit|merge|ready|close|reopen)\b|\bgh\s+api\b[^\n;&|]*\bpulls\b[^\n;&|]*\s(-f|--field|--raw-field|--input|-X\s*(POST|PATCH|PUT)|--method\s+(POST|PATCH|PUT))\b
---

**Commit, push or pull request action detected.**

AGENTS.md: never commit, push, or create or update a pull request unless the user explicitly asked for that action in this conversation. A request to implement, fix, test, review or prepare changes is not permission.

If the user did ask for a commit:
- Use Conventional Commits with a device or feature scope, e.g. `fix(wireless): bound failed discovery retries`.
- Subject only, imperative, no body. Use `sgtaziz` for maintainer attribution.
