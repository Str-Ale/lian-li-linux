---
name: warn-println-in-daemon-libs
enabled: true
event: file
action: warn
conditions:
  - field: file_path
    operator: regex_match
    pattern: ^(?!.*/src/bin/)(?!.*/src/main\.rs$).*/crates/lianli-(shared|control|transport|devices|media|evdi|display|session|daemon)/src/.*\.rs$
  - field: content
    operator: regex_match
    pattern: \b(e?println|e?print|dbg)!\s*\(
---

**`println!`, `print!` or `dbg!` in daemon or library code.**

AGENTS.md: use `tracing` rather than `println` in daemon and library code, at a level that fits the call frequency. Never log informationally inside frame loops or high-frequency polling, and rate-limit or deduplicate repeated failures.

User-facing output from a CLI command (for example `lianli-daemon lcd clean`) may print. Remove `dbg!` before finishing.
