---
name: warn-python-file-edits
enabled: true
event: bash
action: warn
pattern: \bpython[0-9.]*\b[\s\S]*(open\([^)]*['"](?=[rwxabt+]*[wxa+])[rwxabt+]{1,3}['"]|\.write_(text|bytes)\(|\bfileinput\b)
---

**Python is writing files.**

AGENTS.md: do not use Python to edit files. Use the Edit or Write tools so changes stay reviewable and scoped. Python is still fine for reading data or running the project's own tools and tests.
