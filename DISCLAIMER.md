# Disclaimer

This fork of [Lian Li Linux](https://github.com/sgtaziz/lian-li-linux) adds experimental 3D themes, screen motor control and Hyprland desktop-mode rotation for the HydroShift II OLED Curve AIO. Hyprland rotation affects every Lian Li panel in desktop mode, but was only tried on the OLED Curve. An earlier build of these features was tested on one unit; the fixes since then have not run on hardware. The fork is meant for personal use on hardware you own. **Use it at your own risk.**

## No warranty or liability

This fork is provided **"as is", without warranty of any kind**. The fork's software uses the same [MIT license](LICENSE) as upstream. Compatibility with any product, firmware revision or Linux distribution is not guaranteed.

As far as the law allows, no upstream or fork author or contributor is liable for any damage or loss connected with this fork or its use. This includes hardware damage or wear, data loss, downtime, fire or property damage, and third-party claims.

## Risks

Device protocols are reverse-engineered. Behavior can differ from L-Connect 3 and between firmware revisions. Brightness, screen position and other device state survive daemon restarts.

The screen motors do not report their position. The daemon tracks only its own moves. If the screen is moved any other way (L-Connect 3, by hand, a remount) or one of its moves is blocked, the next move starts from a wrong position. That move can drive the screen into an end stop, the case, cables, the GPU or a side panel. Nothing detects collisions or stalls. Calibration deliberately drives both motors against their end stops.

## Your responsibilities

You are solely responsible for your hardware, its cooling and your use of this fork.

- Monitor your temperatures. Do not rely on the [cooling fail-safe](README.md#cooling-safety) alone: it needs the daemon running and cannot correct a speed set too low.
- Never control the device from L-Connect 3 (including in a VM) and this daemon at the same time.
- Clear the screen's path before you calibrate or move it.
- Recalibrate after using L-Connect 3, and after a move by hand, a blocked move, a remount, or an AIO power loss or reset during a move.

## Third parties

L-Connect 3's 3D theme videos, sprites and templates belong to Lian Li or its licensors. This fork neither distributes nor licenses them. You import them from your own L-Connect 3 installation and must have the right to use them.

Scarlet Oath, Sundiver and Counterflow were made for this fork. Their downloads contain no Lian Li media. [Separate media terms](MEDIA-TERMS.md) cover the films, artwork, previews and music for Scarlet Oath and Sundiver, including both Cinema editions. Counterflow's `CREDITS.md` explains its MIT license and font credit.

Lian Li, L-Connect and HydroShift are trademarks of their owners. This fork is not affiliated with, sponsored or endorsed by Lian Li or the upstream maintainer, sgtaziz.

## Acceptance

By using this fork, you accept this disclaimer. If you disagree, do not use it. This file supplements the [LICENSE](LICENSE) without replacing it.
