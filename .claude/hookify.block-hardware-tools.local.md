---
name: block-hardware-tools
enabled: true
event: bash
action: block
pattern: (?m)\bcargo\s+(\+\S+\s+)?run\b(?![^\n;&|]*\s--\s+(--help|-h|--version|-V|capabilities|check-media-\w+)(\s|$))[^\n;&|]*(lianli-(daemon|control|session|devices)\b|bind[_-]tool\b|desktop[_-]mode[_-]probe\b)|\bcd\s+\S*crates/lianli-(daemon|control|session|devices)\b[^\n|]*(&&|;)\s*cargo\s+(\+\S+\s+)?run\b|(^|[;&|(`])\s*(\w+=\S*\s+)*((sudo|doas|exec|nohup|env|time|timeout|strace|ltrace|gdb|valgrind|python3?)(\s+(-\S+|\w+=\S*|\d+[smhd]?))*\s+)*((?!\S*crates/)\S*/)?(lianli-daemon|lianli-control|lianli-session|bind_tool|desktop-mode-probe|hs2-motor)(?=\s|$|[;&|)`])(?!\s+(--help|-h|--version|-V|capabilities|check-media-\w+|status)(\s|$))
---

**Blocked: this runs a tool that controls hardware or services.**

The command starts the daemon, `lianli-control`, `lianli-session`, the wireless bind tool, the desktop-mode probe or `hs2-motor`. AGENTS.md forbids running the daemon, device utilities, binding commands or direct hardware tests unless the user asked for hardware interaction. USB state persists across restarts, and a second hardware owner can wedge devices.

Still allowed: builds, unit tests, `--help`, `--version`, `lianli-daemon capabilities`, `check-media-*` and `hs2-motor status`.

Instead, describe the exact hardware check (devices, connection mode, media mode, lifecycle sequence) in the handoff. If the user explicitly asked for this, ask them to set `enabled: false` in `.claude/hookify.block-hardware-tools.local.md` for the session.
