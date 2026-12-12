---
name: warn-github-pr-actions
enabled: true
event: all
action: warn
tool_matcher: mcp__github__create_pull_request|mcp__github__update_pull_request|mcp__github__merge_pull_request|mcp__github__update_pull_request_branch|mcp__github__push_files|mcp__github__create_or_update_file|mcp__github__delete_file
conditions:
  - field: owner
    operator: regex_match
    pattern: .
---

**GitHub write action detected.**

This GitHub tool commits to a branch or creates, updates or merges a pull request. AGENTS.md allows that only when the user explicitly asked for this exact action in this conversation.
