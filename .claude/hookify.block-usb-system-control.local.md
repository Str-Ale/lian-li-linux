---
name: block-usb-system-control
enabled: true
event: bash
action: block
pattern: \b(usbreset|uhubctl)\b|(>{1,2}|\btee\s+(-a\s+)?|\bof=)\s*/(sys/(bus|devices)|dev/(hidraw|bus/usb|usb))|\budevadm\s+trigger\b|\b(modprobe|rmmod|insmod)\b[^\n;&|]*\bevdi\b|\bsystemctl\b[^\n;&|]*\s(start|restart|try-restart|reload-or-restart|stop|kill|enable|disable|mask)\b[^\n;&|]*lianli
---

**Blocked: USB reset, device write or service change.**

The command resets USB, writes to sysfs or a device node, retriggers udev, loads or unloads EVDI, or starts, stops or enables a Lian Li service. AGENTS.md forbids USB resets, binding and direct hardware tests unless the user asked for hardware interaction, and says to validate packaging in a disposable environment instead of changing the developer's running services.

Read-only checks such as `systemctl status`, `journalctl` and `lsusb` are still allowed. If the user explicitly asked for this, ask them to set `enabled: false` in `.claude/hookify.block-usb-system-control.local.md` for the session.
