# Install the experimental fork on Arch Linux

**[Upstream](https://github.com/sgtaziz/lian-li-linux#installing) is recommended for most users.**
Install it with `yay -S lianli-linux` for standard cooling, lighting and LCD controls.

Choose this fork for [3D themes, lighting, sensor presets, motion or rotation](hs2-oled-curve.md).
The [PKGBUILD](../packaging/archlinux/fork/PKGBUILD) builds **`lianli-linux-str-ale-git`**
from the fork's current `main` on x86-64 Arch. It includes the GUI, daemon, control and
session helpers, service files, USB rules, `hs2-3d-import` and `hs2-motor`.
[Themes](https://lianlinux.ezpztool.ch/) are separate downloads.

> [!IMPORTANT]
> **Already running Lian Li Linux?** [Prepare for the switch](#switch-from-an-existing-installation)
> before installing. Keep the working daemon running throughout the build. The
> [cooling fallback](../README.md#cooling-safety) only works while the daemon runs.

[Avoid accidental replacement](#how-to-keep-the-fork) · [Update the fork](#update-the-fork) · [Return to upstream](#return-to-upstream)

## Install the package

**1. Get the recipe.** Use an up-to-date Arch desktop with a Polkit authentication agent.
Run these commands as your normal user. They use a dedicated directory and replace its
`PKGBUILD` and `src` directory on subsequent builds.

```bash
sudo pacman -S --needed base-devel git &&
mkdir -p ~/build/lianli-linux-str-ale-git &&
cd ~/build/lianli-linux-str-ale-git &&
curl -fLO https://raw.githubusercontent.com/Str-Ale/lian-li-linux/main/packaging/archlinux/fork/PKGBUILD &&
cat PKGBUILD
```

**2. Review and build.** Check that the recipe pulls from `https://github.com/Str-Ale/lian-li-linux`.
If the previous commands succeeded, run this in the same directory.

```bash
makepkg -Csi
```

[makepkg](https://man.archlinux.org/man/makepkg.8.en) fetches dependencies and builds the app.
Allow several minutes and stay online. If prompted for a Cargo provider, Arch's `rust`
package works. Review pacman's installation prompt.
Replacing **one** of `lianli-linux` or `lianli-linux-git` in the same transaction is expected
when switching from the AUR. Cancel if unrelated packages would be removed.

## First launch

1. Open **Lian Li Linux**. On a fresh install, choose **User (at login)** for desktop use
   or **System (at boot)** for cooling before login. Select **Enable and start** and authorize it.
   If switching packages, [restart the current mode](#restart-the-current-mode) instead.
2. Check **Installation Health** and confirm live temperatures, fan speeds and pump RPM
   before putting the machine under load. If devices are missing, check
   [USB access](usb-permissions.md) and [service setup](service-modes.md).
3. For themes, enable **Use H.264** for the Curve on **Devices**. Follow the
   [theme instructions](hs2-oled-curve.md#3d-themes) for your service mode, then open
   **LCD → 3D theme → Refresh**, select a theme and choose **Save all**.
   Screen movement is optional. Read the [motor precautions](hs2-oled-curve.md#screen-motors)
   before calibration or movement.

## Switch from an existing installation

**Before installing**, note the active mode and configuration path in **Settings**.
Save pending edits and keep a separate backup of that directory, including profiles,
templates, presets and media. The usual paths are `~/.config/lianli/` for User and
`/var/lib/lianli/` for System. [Automatic backups](state-backups.md) keep only one previous save.
Keep the previous package available for rollback. Quit the GUI, including its tray icon.

<details>
<summary>Previously installed by hand or using custom service overrides?</summary>

Check the paths. A local build can report the same version as upstream.

```bash
pacman -Qo /usr/bin/lianli-daemon
type -a lianli-gui lianli-daemon lianli-session lianli-control hs2-motor hs2-3d-import
systemctl --user show -p ExecStart -p DropInPaths lianli-daemon.service lianli-session.service
systemctl show -p ExecStart -p DropInPaths lianli-daemon-system.service
```

Missing Curve tools are normal on upstream. If you copied files manually, check for
unowned files, older launchers in `~/.local` or `/usr/local/bin`, and systemd overrides.
The package uses `/usr/bin`. Back up and retire only your own overrides when the package
is ready. After changing unit overrides, run `systemctl --user daemon-reload` for user
units or `sudo systemctl daemon-reload` for system units. Check the paths again.
A manual daemon or a Distrobox installation needs its own [handoff](service-modes.md)
before a native daemon can take over.

</details>

[Install the package](#install-the-package) with the existing service still running.
If pacman reports file conflicts, check each path with `pacman -Qo` and move only
confirmed manual copies aside before retrying. Never force an overwrite.

### Restart the current mode

The fork package leaves the running processes alone. After a successful switch or rebuild,
restart **only the mode you were using**. Never run both hardware services.

| Existing mode | Command |
| --- | --- |
| User | `systemctl --user restart lianli-daemon.service` |
| System | `sudo systemctl restart lianli-daemon-system.service` |

In either mode, refresh the graphical session helper and open the packaged GUI.

```bash
systemctl --user restart lianli-session.service
/usr/bin/lianli-gui
```

Confirm the original mode, settings and live cooling readings in the GUI. If the daemon
fails to start, keep the machine idle and [check the service](troubleshooting.md#gui-is-offline)
or restore the known working package before resuming use.

## How to keep the fork

| What's installed | What an update can do |
| --- | --- |
| A local build named `lianli-linux` or `lianli-linux-git`, or fork files copied over an AUR package | [yay](https://github.com/Jguer/yay) can offer an upstream upgrade or rebuild. Accepting it overwrites the package's files, including binaries in `/usr/bin`. |
| `lianli-linux-str-ale-git` from this guide | The [distinct name and conflicts](https://man.archlinux.org/man/PKGBUILD.5.en) keep the fork separate from both AUR packages. Decline prompts to remove it unless you're switching back. A missing AUR package notice is expected for a local build. |
| A launcher or service override outside the package | It can continue starting an older executable after an update. Check the paths above. |

If you still use a custom build under an upstream name, you can temporarily skip that
name for one update with [`--ignore`](https://man.archlinux.org/man/pacman.8.en), for example
`yay -Syu --ignore lianli-linux`. For repeated updates, [`IgnorePkg`](https://man.archlinux.org/man/pacman.conf.5.en)
under `[options]` in `/etc/pacman.conf` can hold the installed name, for example
`IgnorePkg = lianli-linux`. Use `lianli-linux-git` instead if that is the installed name.
Check the transaction every time. Holds can miss fixes and leave a binary incompatible
with updated libraries. Remove the hold when switching. The separately named fork needs no hold.

## Update the fork

The GUI checks upstream releases. To update the fork, save and quit the GUI, repeat the
[install steps](#install-the-package) including the recipe download, then
[restart the current mode](#restart-the-current-mode). Cancel installation if Git failed
to fetch updates. A cached checkout may be stale. Compare `pacman -Q lianli-linux-str-ale-git`
with [fork main](https://github.com/Str-Ale/lian-li-linux/commits/main/) to verify the revision.

Rebuild after incompatible library changes, such as an FFmpeg major update. For the same
revision, `makepkg -Csif` lets makepkg recreate the existing archive.

Keep the built archive local. It can contain build paths and package metadata.
To share the fork, link to the [recipe](../packaging/archlinux/fork/PKGBUILD).

## Return to upstream

Back up the current state first. **Before switching**, [migrate old 3D entries and saved profiles](hs2-oled-curve.md#switching-to-a-build-without-3d-themes).
Older daemons can reject an entire configuration containing a legacy `"type": "theme3d"`
entry, including its cooling settings. Choose ordinary media if you want to avoid a
fallback to video without gauges. Never restore [`hs2-screen-position.json`](hs2-oled-curve.md#position-file)
from a backup.

Remove any temporary package hold. Install the [upstream release](../README.md#arch-linux-aur)
with `yay -S lianli-linux`, review the conflict and replace the fork in the same transaction.
[Restart the current mode](#restart-the-current-mode) and check cooling and configuration again.
