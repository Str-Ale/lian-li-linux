---
name: warn-generated-dir-edits
enabled: true
event: file
action: warn
conditions:
  - field: file_path
    operator: regex_match
    pattern: ^(?!/tmp/|/var/tmp/).*/(vendor|target|tmp|result|node_modules|dist)/|/crates/lianli-gui-old/|/src-tauri/gen/
---

**Editing generated, third-party or excluded code.**

AGENTS.md treats `vendor/`, `target/`, `tmp/`, generated frontend output and packaged build trees as generated or third-party content, and `crates/lianli-gui-old` is excluded from the workspace. Edit them only when the task specifically targets them. Make source changes in the owning crate instead.
