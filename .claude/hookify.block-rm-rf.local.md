---
name: block-rm-rf
enabled: true
event: bash
action: block
pattern: \brm\b(?=[^\n;&|]*\s(-[a-z]*r|--recursive\b))(?=[^\n;&|]*\s(-[a-z]*f|--force\b))
---

**Blocked: recursive forced delete (`rm -rf` or a variant).**

The command combines a recursive and a forced `rm`, in any letter case, flag order or spelling (`-rf`, `-fr`, `-Rf`, `-r -f`, `--recursive --force`). A wrong path or an empty variable deletes files with no confirmation and no undo.

Safer options:
- Use `cargo clean` for build output.
- Delete specific files by name, or drop `-f` so errors surface.
- Preview with `git clean -n` before running `git clean`.

If the user explicitly asked for this deletion, ask them to set `enabled: false` in `.claude/hookify.block-rm-rf.local.md`, or `action: warn` to only warn.
