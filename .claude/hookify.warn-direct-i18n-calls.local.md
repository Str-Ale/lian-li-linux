---
name: warn-direct-i18n-calls
enabled: true
event: file
action: warn
conditions:
  - field: file_path
    operator: regex_match
    pattern: ^(?!.*/crates/lianli-gui/src/i18n/)(?!.*/crates/lianli-gui/src/utils/(backendText|findingText)\.ts$).*/crates/lianli-gui/src/.*\.(vue|ts|tsx)$
  - field: content
    operator: regex_match
    pattern: \buseI18n\b|\$t[ce]?\(|\bi18n\.global\.(t|te|tc|tm|rt)\(
---

**Direct vue-i18n call outside the i18n helpers.**

AGENTS.md: use `useTranslate()` in components and `tr()` in plain TypeScript. Both accept only a typed `MessageKey`. Do not call `useI18n`, `$t` or `i18n.global.t` directly.

- Call `tr()` where the text is read, never at module load.
- Map dynamic values to keys with an explicit typed record instead of building key strings.
- Show backend text with `backendText(english, ui)`.
- Add every new key to all locales (`en`, `es`, `zh-CN`) in the same change.
