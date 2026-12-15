# HydroShift II OLED Curve: experimental features

This fork of [Lian Li Linux](https://github.com/sgtaziz/lian-li-linux) builds on v1.3.5 with three features for the Lian Li HydroShift II OLED Curve AIO.

- 3D themes on the LCD with optional [theme lighting](#theme-lighting)
- Control of the motorized screen
- Screen rotation in Hyprland desktop mode

Upstream already supports this AIO's LCD, RGB and pump. Theme playback shares LCD streaming code with other media. Theme lighting uses the wired RGB renderer and the SL-Infinity hub's existing group effects. The rotation change affects every Lian Li panel in desktop mode on Hyprland, but was only tried on the OLED Curve.

> **Note:** These features are experimental.
>
> - The protocols were reverse-engineered from USB captures of L-Connect 3, so behavior can differ between firmware revisions.
> - AI coding agents helped write and review the code. The fork's maintainer tested selected features on a single unit. [Status](#status) shows what was checked.
> - A later build loaded a pre-release configuration and ran Scarlet Oath Cinema with theme lighting. Physical checks are still pending for motor position tracking, helper exit status, managed copies, sensor and overlay recovery, the editor and the newer Hyprland rotation paths. The motor commands, step counts and calibration sequence are unchanged from the tested build.
>
> Read the [disclaimer](../DISCLAIMER.md) first. Neither sgtaziz nor Lian Li endorses this fork, so [report problems](#reporting-problems) with these features to the fork, not upstream.

## Status

| Feature | What it does | Hardware check | Provisional |
|---|---|---|---|
| 3D themes | Imports L-Connect 3D themes and plays them with live sensor values | On one Curve, a numbered test animation and its overlay matched through repeated loops at 25 and 15 fps. Switching to a theme without ranges restored continuous visibility. | Number formatting, choice of 3- or 4-digit sprites, 4-digit spacing, exact frame endpoints |
| [Sundiver and Sundiver Cinema](#sundiver) | A 100-second flight with or without live readings | Offline checks only | Playback, gauge placement and the loop on the panel |
| [Scarlet Oath and Cinema](#scarlet-oath) | A 50-second animated loop with or without gauges | Cinema ran on one OLED Curve | Gauge placement and live readings |
| [Theme lighting](#theme-lighting) | Drives selected wired lights from a theme's color cues | Scarlet Oath Cinema with the OLED ring and two banks of three wired SL-Infinity fans | Display latency, LED orientation, recovery and Sundiver timing |
| Counterflow theme | An original 3D theme, offered as a download | Earlier build, one unit: played for hours with live CPU temperature and load. Not yet run with this fork's daemon | Number formatting, choice of 3- or 4-digit sprites, 4-digit spacing |
| 3D video background | Uses a theme's video as a template background | Not confirmed | - |
| Screen motors | [Motion planner](#plan-a-movement), saved presets, keyboard shortcuts, calibration and `hs2-motor` | One unit moved after calibration on an earlier build. The planner and sequence execution have only been tested in software. | Physical playback, cancellation, global shortcuts and travel rates, especially for tilt |
| Hyprland rotation | Keeps the monitor rule's transform (0-3) in desktop mode, on every Lian Li panel, and streams flipped transforms (4-7) unrotated | Earlier build, one OLED Curve on Hyprland 0.57: transforms 1 and 3 worked. 180° turns, other panels, Hyprland before 0.57 and the flipped fallback are not confirmed | - |

For all three features:

- Do not drive the device from L-Connect 3 (for example in a VM with USB passthrough) and from this daemon at the same time.
- Hardware state can survive a daemon restart. The screen estimate is reused only for a verified handoff on the same USB connection.
- Theme lighting can change selected LEDs. Themes and rotation leave the screen motors alone. Read the [motor warning](#screen-motors) before moving the panel.

## Installing the fork

**Arch Linux** users can [install the fork as a package](arch-linux.md). It includes both Curve tools in `/usr/bin`. Skip the manual steps below. Both AUR packages build upstream. If you previously installed the fork by hand, [check for old overrides](arch-linux.md#switch-from-an-existing-installation) before switching.

### Manual installation

These steps are for native installations on writable systems. On immutable hosts, prefer the [upstream Distrobox setup](distrobox.md). Its packaged app lacks the experimental features.

1. If you already use Lian Li Linux, note the service mode and configuration path in **Settings**. Save your edits, back up the configuration directory and media, then quit the GUI, including the tray icon. Keep the daemon running throughout the build.
2. Follow steps 1–3 in [Building from source](building-from-source.md) to clone the fork and build it. For an update, first bring your fork checkout up to date and refresh its submodules.
3. Only after a successful build, remove any upstream package that owns the files you are about to install. Otherwise an upgrade can overwrite them. Removal can stop the running daemon and disable its service. While it is stopped, the [cooling fallback](../README.md#cooling-safety) is unavailable. Keep the machine idle and proceed immediately.
4. Follow steps 4–5 in [Building from source](building-from-source.md) to install USB rules, binaries and service files. On an upgrade, restart only the previous mode. For User, run `systemctl --user restart lianli-daemon`. For System, run `sudo systemctl restart lianli-daemon-system`. If removal disabled the service, re-enable that same mode. In either case, run `systemctl --user restart lianli-session`, reopen `/usr/bin/lianli-gui` and check the fan and pump readings.
5. Complete step 6 for desktop integration and install the helper tools below. For a fresh installation, follow [First launch](../README.md#first-launch) and verify cooling before setting up themes.

### Curve helper tools

For a manual build only, install both scripts from the repository root.

```bash
sudo install -Dm755 tools/hs2-3d-import/hs2_3d_import.py /usr/local/bin/hs2-3d-import
sudo install -Dm755 tools/hs2-motor/hs2-motor /usr/local/bin/hs2-motor
```

Both scripts run with `/usr/bin/python3`. `hs2-motor` needs no extra modules. `hs2-3d-import` also needs:

- `ffmpeg` in `PATH`, which is already an upstream dependency. It must support the `-display_rotation` input option, which the importer uses to tag `video.mp4`. Older ffmpeg releases lack it, and then every theme that has a video reports `failed:` and the importer exits with status 1.
- Pillow for the system Python, not in a virtual environment:

  ```bash
  sudo pacman -S python-pillow     # Arch
  sudo apt install python3-pil     # Ubuntu / Debian
  sudo dnf install python3-pillow  # Fedora
  ```

## 3D themes

L-Connect 3 offers 3D themes for the OLED Curve. The daemon loops H.264 video on the panel and sends live readings as a transparent overlay about once a second. When the global **Max FPS Limit** is below the native rate, it prepares a capped copy at the original animation speed. This takes extra time and temporary space. At the native rate it streams the original file.

Browse the [gallery](https://lianlinux.ezpztool.ch/) for previews and follow each theme's download link. New packs are on [the gallery's GitHub releases](https://github.com/Str-Ale/lianlinux-gallery/releases). Earlier downloads include the [Inkfall collection](https://github.com/Str-Ale/lian-li-linux/releases/tag/inkfall-1), [Scarlet Oath](#scarlet-oath), [Sundiver](#sundiver) and [Counterflow](#counterflow). Scarlet Oath and Sundiver each include a Cinema edition. These themes work independently of L-Connect 3 files. The fork ships none of Lian Li's videos, sprites or templates. You can [import those separately](#import-the-themes) from your own installation.

The fork's [media terms](../MEDIA-TERMS.md) cover original media releases and gallery previews unless a file or release specifies different terms. Personal use, local changes and noncommercial videos of your setup are welcome. Get permission before rehosting or redistributing the media or using it commercially. The software, installers, editable lighting tracks and Counterflow remain MIT-licensed.

### Scarlet Oath

A paper crane lights up a rainy city. This 2D animation uses the fork's **3D theme** playback mode. The 50-second loop runs at 25 fps. Scarlet Oath displays two live gauges with a choice of 19 metrics. Scarlet Oath Cinema leaves the whole picture clear. The panel plays silently. The film contains lightning flashes.

1. [Install the fork](#installing-the-fork) and enable **Use H.264** for the OLED Curve.
2. Get `Scarlet-Oath-HS2.tar.gz` and `Install-Scarlet-Oath.sh` from the [Scarlet Oath release](https://github.com/Str-Ale/lian-li-linux/releases/tag/scarlet-oath-1). Keep them in the same directory. For the user service, run the following from there as your desktop user.

   ```bash
   echo "392db8050552fe47c1ddc174709cae092d3161a4a1f7c14ee56c458dfbd1ecdc  Install-Scarlet-Oath.sh" | sha256sum -c - &&
     bash ./Install-Scarlet-Oath.sh
   ```

   The installer verifies the archive and stops if either theme folder already exists. The two editions share video files through hard links. Keep the folders together. For the system service, follow [With the system service](#with-the-system-service) after extraction.
3. Open **LCD → 3D theme → Refresh**, choose either tile and click **Save all**.

Scarlet Oath Cinema streamed across two loops with a 45-LED ring and six wired fans on one system. Fan and pump readings remained active. The setup logged occasional slow H.264 transfers and a buffer warning when switching media. The live gauges and the fix for restoring static colors after a failed write have been checked offline.

### Theme lighting

[![Rendered simulation of the split red and blue OLED ring and two banks of fans](screenshots/scarlet-oath-rgb.jpg)](https://lianlinux.ezpztool.ch/#lighting)

[Watch the rendered simulations](https://lianlinux.ezpztool.ch/#lighting) or [download the tracks and films](https://github.com/Str-Ale/lian-li-linux/releases/tag/scarlet-oath-1).

An optional `lighting.json` next to `theme.json` can extend the movie's colors onto the OLED ring and selected wired devices. Lighting is off by default. Some tracks contain bright flashes.

With a matching fork daemon and GUI, save a regular RGB effect first, enable **Use H.264**, then open **3D theme** and choose **Refresh**. Select a theme with a track, choose devices under **Follow theme lighting · Experimental** and **Save all**. Clear the selections and save to return to your regular effects.

Each 3D video on the same LCD entry remembers its selected devices, position, brightness, delay and ring offset. You can switch between videos while editing. **Save all** keeps the settings for every video you edited. New videos start with theme lighting off.

To reuse the current setup, enter a name under **Follow theme lighting** and choose **Save as preset**. On a different video with a lighting track, select that preset and choose **Apply**. This copies the settings. Editing the copy leaves the preset and the first video alone. If a device is offline or another effect controls it, the app keeps the saved preset and disables **Apply** until all its devices are available.

The daemon estimates playback time from USB transfers. Each loop provides another timing reference. The screen reports buffer status without a display timestamp, so use **Delay** to line up the physical lights. The SL-Infinity hub changes per-fan colors at scene boundaries. The OLED ring can follow the transitions between them.

See the [lighting tracks and setup guide](../tools/hs2-theme-lighting/README.md) for Scarlet Oath and Sundiver, calibration and the file format.

### Sundiver

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="https://raw.githubusercontent.com/Str-Ale/lian-li-linux/main/docs/screenshots/sundiver.jpg">
  <img src="screenshots/sundiver.webp" width="640" alt="Three ships fly through a gate toward an ocean of ice spires. Simulated CPU temperature and load appear below.">
</picture>

Three ships fly through a ring system, an icy ocean, an eclipse and a shoal of glowing jellyfish. Both editions loop the same silent 100-second video at 25 fps. **Sundiver** shows CPU temperature and load by default. Each gauge supports [19 metrics](#choose-a-theme). **Sundiver Cinema** hides both gauges.

The [Sundiver release](https://github.com/Str-Ale/lian-li-linux/releases/tag/sundiver-1) includes the theme pack, a panel preview with simulated readings, a 50 fps film with sound and the original music in FLAC. Only `Sundiver-HS2.tar.gz` (622 MiB) goes in the installation steps below.

1. [Install the fork](#installing-the-fork) and enable **Use H.264** for the OLED Curve on the **Devices** page.
2. For the user service, start in an empty directory. Download the pack, check its SHA-256 digest and extract both folders together. The two editions share video files through hard links. Keep them on the same filesystem and avoid editing either copy in place.

   ```bash
   library="${XDG_CONFIG_HOME:-$HOME/.config}/lianli/3d-themes" &&
     curl -fLO https://github.com/Str-Ale/lian-li-linux/releases/download/sundiver-1/Sundiver-HS2.tar.gz &&
     echo "d0997676c0bad06cf98a54ba2ab5402c93636337a1f6bf78823be1ebadc5eb47  Sundiver-HS2.tar.gz" | sha256sum -c - &&
     mkdir -p "$library" &&
     tar --no-same-owner --keep-old-files -xzf Sundiver-HS2.tar.gz -C "$library"
   ```

   The command keeps existing files. If either folder already exists, move it out of the library before installing an update. For the system service, follow [With the system service](#with-the-system-service) after extracting into the user library.

3. Open the **LCD** page, select **3D theme**, click **Refresh** and look for both tiles. [Choose a theme](#choose-a-theme) and click **Save all**. If the tiles are missing, check the library next to the daemon's **Configuration file** in **Settings**.

The fork loaded both themes and drew all 19 metrics with supplied values offline. Two consecutive passes through the encoded video produced matching sequences of 2,500 downscaled luma frames. The physical display, the gauge positions on the curve and the loop on the device still need testing.

### Counterflow

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="https://raw.githubusercontent.com/Str-Ale/lian-li-linux/main/docs/screenshots/counterflow.jpg">
  <img src="screenshots/counterflow.webp" width="640" alt="Counterflow with simulated CPU temperature and CPU load readings: a gyroid lattice cube with amber and cyan coolant">
</picture>

Counterflow is an original 3D theme made for this fork, so it needs no L-Connect 3 files; like the imported themes, it needs this fork's daemon and GUI (see [Installing the fork](#installing-the-fork)), not the upstream packages. A cube of gyroid lattice stands on one corner and turns slowly in the black. Amber (hot) and cyan (cold) coolant flows through its two interlaced channel networks in opposite directions, like a counterflow heat exchanger. The 24 s loop has no seam. The left value shows CPU temperature and the right one CPU load; either can show another metric, as [Choose a theme](#choose-a-theme) describes.

It is a download on the fork's [releases page](https://github.com/Str-Ale/lian-li-linux/releases/tag/counterflow-1): `counterflow-1.tar.gz`, about 30 MB, holds the theme folder with both videos. These commands download it into the current folder, check it and install it for the user service. Each step runs only if the one before it worked:

```bash
curl -fLO https://github.com/Str-Ale/lian-li-linux/releases/download/counterflow-1/counterflow-1.tar.gz &&
  echo "9ecf210316f549c1a18e486e96b12a0357089cf1da3305e7373f358cf52ce1c2  counterflow-1.tar.gz" | sha256sum -c &&
  mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}/lianli/3d-themes" &&
  tar -xzf counterflow-1.tar.gz -C "${XDG_CONFIG_HOME:-$HOME/.config}/lianli/3d-themes"
```

For the system service, which reads `/var/lib/lianli/3d-themes`, run these instead. `stat` prints the owner of `/var/lib/lianli`, normally `lianli`. If that folder does not exist, which means the system service was never set up, `stat` says so and nothing runs with `sudo`. The commands give the library to the `lianli` account, as [With the system service](#with-the-system-service) does:

```bash
curl -fLO https://github.com/Str-Ale/lian-li-linux/releases/download/counterflow-1/counterflow-1.tar.gz &&
  echo "9ecf210316f549c1a18e486e96b12a0357089cf1da3305e7373f358cf52ce1c2  counterflow-1.tar.gz" | sha256sum -c &&
  stat -c %U /var/lib/lianli &&
  sudo mkdir -p /var/lib/lianli/3d-themes &&
  sudo tar -xzf counterflow-1.tar.gz -C /var/lib/lianli/3d-themes &&
  sudo chown -R lianli:lianli /var/lib/lianli/3d-themes
```

These commands were checked on one machine. As with imported themes, the system service itself has not played the theme.

Then pick **Counterflow** as [Choose a theme](#choose-a-theme) describes, after **Refresh** if the grid is already open. Like every 3D theme, it needs **Use H.264** turned on for the screen on the **Devices** page. You can delete `counterflow-1.tar.gz` afterwards.

To update it to a later release, first delete the old folder, or move it out of `3d-themes`, so that nothing of the old release stays behind: `rm -r "${XDG_CONFIG_HOME:-$HOME/.config}/lianli/3d-themes/counterflow"`, or `sudo rm -r /var/lib/lianli/3d-themes/counterflow` for the system service. Then install the new release as above. If Counterflow is on the screen, restart the daemon afterwards (`systemctl --user restart lianli-daemon`, or `sudo systemctl restart lianli-daemon-system`): until then it keeps playing the release it loaded.

If Counterflow does not show up after **Refresh**, the daemon reads another folder: it lists themes only from the `3d-themes` folder next to its `config.json`, which is not the one the commands used when, for example, `XDG_CONFIG_HOME` is set only in your shell, or when you used the commands for one service while the other one is running. **Settings** shows that file as **Configuration file** under **Daemon Status**. The LCD card also names the folder when it finds no theme there, and **Installation Health** names it when it says that `counterflow` is not in the theme library. Extract the archive into that folder, creating it first if needed, or use the system-service commands above for `/var/lib/lianli/3d-themes`. Ignore the `hs2-3d-import` command they suggest: the importer reads only L-Connect files.

- The image above shows the theme's own video with simulated readings, not a capture from the panel.
- The video is full range: its black is Y=0, the lowest level. On the tested unit, in a dark room, that black looked as dark as the case around the panel, while limited-range black (Y=16), which L-Connect's own themes use, showed as a faint grey.
- It played for hours on one unit with an earlier build of the 3D theme support, with live values and no stream errors once the daemon had loaded it. When its files were replaced while it played, the LCD restarted several times ("LCD buffer did not drain") until the daemon loaded it again. It has not run with this fork's daemon. Without the hardware, the fork's own theme code was checked to load it and to draw the same overlays as the build that played it.
- It was made by Claude, an AI model by Anthropic, for this fork: the video, the sprites and the preview, and the unpublished program that rendered the video. `CREDITS.md` in the theme folder gives the license (MIT) and the font credit.

### Import the themes

1. In L-Connect 3 on Windows, download the 3D themes for the OLED Curve.
2. Copy `C:\ProgramData\Lian-Li\L-Connect 3\hydroshift-ii-oled-curve` to Linux, for example from a dual-boot Windows partition or with a USB stick. Explorer hides `ProgramData` by default. The importer reads the `template` and `video` subfolders.
3. Run the importer on the copied folder:

   ```bash
   hs2-3d-import --source /path/to/hydroshift-ii-oled-curve
   ```

The importer writes one folder per theme to `~/.config/lianli/3d-themes/<id>/`. If `$XDG_CONFIG_HOME` is set, it writes to `$XDG_CONFIG_HOME/lianli/3d-themes/<id>/` instead. `--dest DIR` writes somewhere else.

The daemon lists themes only from the `3d-themes` folder next to its `config.json`. When it finds none there, the OLED Curve's LCD card names that folder and shows the import command with `--dest` set to it. Use that command if the themes do not appear after an import.

L-Connect XOR-obfuscates the first 2 KB of each video (an "lgbl" header). For each theme, the importer:

- restores the plain H.264 stream, so it can be sent to your own device;
- adds an MP4 copy and a preview image;
- extracts the theme's sprites and their positions.

| Output | Meaning |
|---|---|
| `<id>: N slots, N labels, N units` | Imported. A theme with 0 slots, such as 3D13, plays its video without values. |
| `<id>: skipped (no video)` | The theme has no video of its own. 3D2 and 3D4, which point at generic videos that are not theirs, are skipped. |
| `<id>: failed: <error>` | That theme was not imported. The other themes continue. |
| `no 3D*.template files under ...` | `--source` is not the `hydroshift-ii-oled-curve` folder. |

The exit status is 0 when at least one theme was imported. Each theme is built in a temporary folder and swapped in only when it is complete, so a failed import keeps the previous copy. You can re-run the importer after downloading more themes.

### With the system service

The system service runs as the `lianli` account and reads `/var/lib/lianli/3d-themes`. The LCD card's command names that folder, but your own account cannot write to it. Import into your user folder instead, then copy the library and give it to the `lianli` account:

```bash
sudo cp -r "${XDG_CONFIG_HOME:-$HOME/.config}/lianli/3d-themes" /var/lib/lianli/ &&
  sudo chown -R lianli:lianli /var/lib/lianli/3d-themes
```

This has not been tested. Repeat both commands after each import. A service switch that copies settings copies a 3D theme entry's video, but not the theme library, so copy the library for the new service as well.

### Choose a theme

1. On the **LCD** page, select the OLED Curve's screen.
2. Set **Media type** to **3D theme**. It is offered only for this LCD.
3. Pick a theme from the grid. **Refresh** reloads the library after an import.
4. Set up each value position, as described below.
5. Click **Save all** to send the settings to the LCD ("Saved and sent to the LCD").

If the card shows "No 3D themes found in" and a folder instead of a grid, the daemon found no usable theme there: the folder is missing, empty or unreadable for the daemon's account, or every `theme.json` in it was rejected. The card then shows the import command for that folder. "Could not list 3D themes:" followed by an error means the request failed, for example because the daemon has no 3D theme support.

The card can also show these messages:

- Turning **Use H.264** off stops the native stream. The daemon tries the MP4 as ordinary video frames without readings or synchronized lighting. The usual frame and memory limits apply. Turn H.264 back on to resume the selected theme.
- The card warns when the selected theme is missing, including when the library is empty. If the source library is missing after a transfer, the managed MP4 can play without overlays. Restore the library and use **Retry failed media** to recover the theme. For system mode, see [With the system service](#with-the-system-service).
- Under **Orientation**, "3D themes play in the orientation L-Connect 3 made them for." replaces the picker.

Each theme remembers its own value settings on this LCD. To keep the same readings across videos, enable the [shared sensor mask](#shared-sensor-mask).

Each value position in the theme gets a block (**Value 1**, **Value 2**) with these settings:

- **Shows** selects the metric drawn there, by name, from the labels the theme provides. Changing it resets that value's sensor and bar maximum.
- **Sensor** defaults to **Automatic**: the daemon picks a sensor for the metric if this machine has one. Without a reading, only the label and unit are drawn.
  - When no sensor is picked and there is no automatic one, the card says "Pick a sensor; there's no automatic one for this value."
  - A picked sensor that is no longer available shows as "Sensor not available", with the hint "The picked sensor is not available on this machine. Pick another sensor or choose Automatic." If the value has no automatic sensor on this machine, the hint is "The picked sensor is not available on this machine. Pick another sensor." That covers every metric in the **Needs a picked sensor** column of the table below, and a metric in its **Automatic sensor, if found** column when the daemon finds no such sensor.
  - If a value's sensor is not available yet, for example before the network is up, the daemon looks for it again about every 2 s, so the value appears once the sensor does.
- **Bar max** appears for a value position that has a progress bar (such as 3D12robotic's) when its unit is GHz, V, MB/s, RPM, W or GB, and is entered in the unit shown next to it. Percent and °C bars always span 0-100. Other bars span 0 to **Bar max**, or 0-100 by default. Network bars always count in MB/s, even while the text shows KB/s. **Reset to default** clears the value.

The table shows, for each unit, which metrics can use an automatic sensor, which always need a picked sensor, and how values are formatted. Each metric is listed by its name in **Shows**, followed by its id in theme files.

| Unit | Automatic sensor, if found | Needs a picked sensor | Shown as |
|---|---|---|---|
| % | CPU usage (CPULOAD), GPU usage (GPULOAD), Memory usage (RAMLOAD) | Drive usage (DRVLOAD) | Whole number |
| °C | CPU temperature (CPUTEMP), GPU temperature (GPUTEMP) | Drive temperature (HDDTEMP) | Whole number |
| RPM | | CPU fan speed (CPUFAN), GPU fan speed (GPUFAN), Pump speed (PUMPLIANLI) | Whole number |
| W | | CPU power (CPUPWR), GPU power (GPUPWR) | Whole number |
| V | | CPU voltage (CPUVOLTAGE), GPU voltage (GPUVOLTAGE) | Two decimals, from a sensor in mV |
| GHz | GPU core clock (GPUCLOCK_G) | CPU clock (CPUCLOCK_G) | Two decimals, from a sensor in MHz |
| GB | Memory used (RAM_GB) | | One decimal |
| KB/s, MB/s | Network upload (UPSPEED), Network download (DOWNDSPEED) | | KB/s as a whole number below 1 MB/s; otherwise MB/s with one decimal |

Negative readings show as 0. Values with four or more digits use the theme's 4-digit sprite set. The formatting rules and the digit-set choice are provisional until a capture of L-Connect confirms them.

**Copy into managed storage**, under **Manage copies** on the LCD page, copies the entry's `video.mp4` like any other video and points the entry at the copy. The theme still plays from the library, so keep the library in place. A 3D theme entry without a theme blocks the copy with "`<screen>`: choose a 3D theme".

### Shared sensor mask

With a matching GUI and daemon, turn on **Shared sensor mask** on a 3D theme. The same strip follows every 3D video on that LCD, including videos with no built-in gauges. It starts with CPU temperature and CPU usage. Use **Add reading** and **Remove** to show one to four readings. Set each metric, sensor and bar maximum as above. Missing readings show two dashes.

**Horizontal position** and **Vertical position** move the whole strip within the screen margins. Zero places it at the left or top edge, 50 centers it and 100 places it at the right or bottom edge. The thumbnail uses sample readings. During H.264 playback the strip follows the theme’s hidden intervals. Turn it off to restore the theme’s own gauges. The last strip stays available when you turn it back on.

**Save as preset** stores a copy of the readings and placement under a name. Select a preset and choose **Apply** to recall it, **Update** to replace it with the current settings, or the trash button to delete it. Each LCD entry can keep 32 sensor masks and 32 lighting presets. All these changes stay in the draft until **Save all**. Presets leave regular RGB effects alone.

### The config entry

A 3D theme is stored in `config.json` as an ordinary video entry with extra `theme3d` settings. `null` keeps the theme's default. Other fields are omitted here:

```json
{"type": "video", "path": ".../3d-themes/3D9tech/video.mp4",
 "theme3d": {"theme": "3D9tech", "slots": [{"metric": "CPUTEMP", "source": null, "bar_max": null}]}}
```

The daemon finds the theme by its id, in `<config dir>/3d-themes/<id>/theme.json`. If that file does not exist, it uses the `theme.json` next to `path`. It plays the `video.h264` from the folder of the manifest it found. `path` must still name a readable file, because the daemon checks it like any other video.

The optional `theme3d.sensor_mask` holds the active strip. Without it, or if the daemon cannot load a usable font, the theme uses its native layout. The optional LCD field `theme3d_preferences` stores inactive video settings by theme ID and the named presets. Neither field changes the files in the theme library. Older daemons may drop these fields when saving.

### 3D video as a template background

1. In the **Template Editor**, set **Background type** to **3D video**.
2. Pick a theme in the **Choose a 3D video** dialog.

The template then uses that theme's `video.mp4` as an ordinary video background at 25 fps, under your own widgets. The theme's sprites are not used. The option is offered for every template. It has not been confirmed on hardware.

### Known limitations

- The first values appear 1-2 s after the video starts.
- Themes can hide readings for up to four parts of a loop. At a lower **Max FPS Limit**, the daemon converts those frame ranges to the prepared video's frame rate.
- If the stream fails, **Installation Health** shows the error. Fix the cause, then use **Retry failed media** there.
- A failure can also leave wrong or blank numbers, or a stalled or black LCD until the daemon restarts (`systemctl --user restart lianli-daemon`, or `sudo systemctl restart lianli-daemon-system` for the system service).
- Themes always play in the panel's native orientation. A screen mounted the other way round cannot rotate them.
- The grid shows still previews. The GUI has no live preview of the values.
- Temperatures are shown in °C only.

### Switching to a build without 3D themes

A daemon without 3D theme support, such as an upstream package, reads an entry saved by this build as a plain video. It plays the theme's `video.mp4` without values, and fan, pump and other settings keep working. How that video is framed on the panel has not been checked.

Pre-release builds of this fork saved the entry as `"type": "theme3d"`, which older daemons cannot parse, so they reject the whole config file and run without any of its fan, pump or LCD settings. This build converts such an entry when it loads the config, but writes the new form only at the next save. If you used a pre-release build, make any change on the LCD page and click **Save all** before you downgrade. A saved profile keeps the old form until you apply it and save it again.

A service switch that copies settings refuses a config or profile that still has the old form. For the config, make any change on the LCD page and save it. For a profile, apply it and save it again, or delete it. Then switch again.

## Screen motors

The OLED Curve's screen tilts from 0 to 45° (270 motor steps, 6 per degree). Its height runs from 0 to 100% (1771 steps). The daemon drives both motors through the LED controller. Use **Motion** in the desktop app to plan a sequence or `hs2-motor` on the command line for individual moves.

> **Warning:** The motors do not report their position. The daemon tracks only its own moves, and calculates every move from the position it stored.
>
> It cannot see the screen move any other way, or a move fall short. Calibrate again after any of these:
>
> - L-Connect 3 moved the screen;
> - the screen was moved by hand;
> - a move was blocked, or a motor stalled;
> - the AIO lost power or was reset while the screen was moving;
> - the AIO was replaced or remounted, or the other service moved it.
>
> A move from a wrong position can drive the screen further than intended: into an end stop, the case, cables, the GPU or a side panel. Nothing detects collisions or stalls.
>
> Nothing in this fork can stop a move once the firmware has accepted it. Ctrl-C in `hs2-motor` only stops the client, and stopping the daemon only cancels commands it has not sent yet.
>
> Make sure the screen has free travel over its whole range before you calibrate or move it.

### Plan a movement

The **Motion** tab appears when the connected daemon detects exactly one OLED Curve motor controller. The controller is separate from the display, so the tab also works in desktop mode. Disconnecting hides the tab, disables shortcuts and leaves an open draft available to edit and save.

1. Open **Motion** and choose **New preset**. A single point saves a pose. For a path, use **Add point** to append a copy of the selected point, or **Capture position** to append the daemon's last tracked pose. Select a row to adjust its tilt, lift and hold time. The arrows change the order.
2. Choose **Preview**. Editing, saving and previewing send no movement commands. Preview uses the tracked starting pose when available and the calibration pose otherwise. The drawing and timing are estimates. They cannot check clearance. Tilt direction depends on your mounting angle.
3. Name the path and choose **Save preset**. The app keeps presets and key bindings in local desktop storage, separate from daemon configuration. **Save a copy** gives the copy a new identity and clears the shortcut.
4. Check the tracked position against the physical screen and clear the entire travel path. If you cannot verify the position, calibrate first. **Move here** goes to the selected point without a hold. **Run once** uses the current editor values, including unsaved changes. Both require confirmation.

A path has 1–16 points. Each point targets both axes together and holds for 0–30 seconds after both should have settled. A run never loops or queues behind another move. The daemon owns the run, so closing the app leaves it running. **Cancel remaining** ends a hold or skips future points. Once either axis has started, the daemon finishes the current point. Wait until the busy indication clears.

### Bind a preset

Select a **Ctrl + Alt + digit** shortcut, save the preset, then choose **Enable shortcuts**. Check clearance for every listed preset. With the main window focused, press the assigned combination outside a text field. A shortcut plays the saved path without another confirmation. **Disable shortcuts** is available in the header.

For a global shortcut, use **Copy desktop command** on the saved preset. Bind the copied `lianli-gui --screen-preset <id>` command in your desktop settings. The app must already be running with shortcuts enabled. Launching a new app session never moves the screen. Renaming a preset preserves its ID. Deleting it or clearing its binding disables that command. The planner leaves desktop shortcut settings unchanged.

Shortcuts start disabled. Editing a preset or changing daemon connections disables them again. A compatible GUI and daemon, a single controller and a known position are required for playback. The GUI can use the selected user or system service. Check the starting pose again after changing services.

### Calibrate

Clear the full path and calibrate before the first move, after rebooting or reconnecting USB, or whenever tracking is uncertain. A relative move also requires a known starting position. Calibration follows the captured L-Connect 3 sequence.

1. tilt 315 steps toward 0°;
2. height 1800 steps down;
3. height 980 steps up (about 55%).

The first two moves ask for more steps than the full travel (315 of 270 and 1800 of 1771), so each motor is driven into its end stop. It is assumed to stall there; whether the firmware stops it at an end switch instead is not confirmed.

```bash
hs2-motor calibrate
```

Calibrate again whenever `hs2-motor status` does not match the screen.

### How the daemon tracks a move

- Before it sends the first command of a move or a calibration, the daemon deletes the stored position. If it cannot, it sends nothing and reports the error.
- During the move, the position is unknown. `GetScreenPosition` reports `moving: true` and no position, and `hs2-motor status` prints "The screen is moving.".
- The firmware never reports when a move ends, so the daemon estimates it: the steps divided by a rate, rounded up, plus 0.5 s. A full height move counts as 7.1 s and a full tilt as 1.5 s. Once every accepted command should have finished, the daemon stores the target position and `moving` turns false.
- The rates are provisional: 270 steps/s for normal moves and 200 steps/s for calibration. They come from the height motor in the L-Connect capture. The tilt motor's speed has not been measured, and the calibration rate assumes that the 1800-step homing move ran its full length.
- After any of these during a move, the position stays unknown and moves are refused until you calibrate: a command that failed or whose reply was lost, a suspend, a daemon restart or crash, or a power cut that stops the computer. `hs2-motor status` then prints "Position unknown: run `hs2-motor calibrate` first.", and the error if the daemon kept running.
- The daemon cannot see a blocked or stalled motor. Once the AIO has accepted a move's last command, the daemon also cannot see the AIO lose power or reset before the move ends. In either case the daemon still stores the target, so calibrate again, as the warning above says.
- A move to the position the screen is already at sends nothing.

### Commands

| Command | Effect |
|---|---|
| `hs2-motor status` | Prints `Angle X° (0-45), height Y%`, "The screen is moving." or "Position unknown: run `hs2-motor calibrate` first.", then `Last error: ...` if the last move failed |
| `hs2-motor calibrate` | Homes both motors, then moves to the default height |
| `hs2-motor angle 30` | Tilt in degrees (0-45); `+5` or `-5` for a relative move |
| `hs2-motor height 60` | Height in percent (0-100); `+10` or `-10` for a relative move |
| `hs2-motor set 30 60` | Angle and height together |

- Targets outside the range are clamped.
- Relative values are added to the position the daemon reports.
- By default the client waits until the daemon reports `moving: false`, that is, until its travel estimate says the screen should have stopped, then prints the status. It polls every 0.5 s for up to 90 s. It exits with status 1 and prints `hs2-motor: <error>` if the move failed, or `hs2-motor: the screen is still moving after 90 s`.
- `--no-wait`, anywhere on the line, returns as soon as the daemon has started the move. It still reports a refused move, but not whether the started move failed: check `hs2-motor status` for `Last error`.
- While the screen is moving, a new move or calibration is refused with "The screen is already moving", and the client exits with status 1. It refuses relative moves itself, before it asks the daemon.
- Desktop shortcuts can call the client directly, for example `hs2-motor --no-wait angle +5`. A press during a move is refused, not queued, so presses do not add up. A 5° step blocks the next press for about 0.6 s, a 10% height step for about 1.2 s.
- The firmware drops a command while that motor is still running. The daemon resends it every 0.5 s for up to 25 s, then reports "Screen motor N stayed busy for 25s".
- "hs2-motor: cannot reach lianli-daemon" means nothing answered at `$XDG_RUNTIME_DIR/lianli-daemon.sock`: the user service is not running, the system service is running instead, or `hs2-motor` ran as another user (for example with `sudo`).

### Position file

The daemon stores a nested step estimate and a connection fingerprint in `hs2-screen-position.json` beside `config.json`. A restart can reuse an estimate saved by the immediately preceding hardware owner on the same continuous USB connection in the same boot. If Linux cannot verify that connection, the estimate lasts only for the current daemon session. If the daemon cannot record its ownership, motor commands stay disabled while cooling continues.

Older position files are unbound and require fresh calibration. An older daemon cannot load the new format. Switching services or configuration roots can invalidate the estimate. Never restore this file from a backup.

- A missing file, or one with a tilt above 270 or a height above 1771 steps, means the position is unknown. Deleting the file forces a new calibration.
- The file is deleted before a move's first command, and written once the move's estimated end has passed. Calibration writes tilt 0 and height 980.

### IPC for scripts

The daemon reads newline-delimited JSON on its socket: `$XDG_RUNTIME_DIR/lianli-daemon.sock` for the user service. Replies have `"status": "ok"` with `data`, or `"status": "error"` with `message`.

| Method | Params | Reply data |
|---|---|---|
| `GetScreenPosition` | `{}` | `device_id`, `calibrated`, `moving`, `angle`, `height`, `tilt_steps`, `height_steps`, `angle_max`, `last_error`, `last_error_ui`, `supports_sequences`, `sequence` |
| `SetScreenPosition` | `{"angle": 30, "height": 60}`; either can be left out | `accepted`, `device_id`, and the clamped target `angle` and `height` |
| `CalibrateScreenPosition` | `{}` | `accepted`, `device_id` |
| `RunScreenSequence` | `device_id`, `expected_tilt_steps`, `expected_height_steps` from the confirmed idle position, and `steps` such as `[{"angle":15,"height":55,"hold_ms":500}]` | `accepted`, `run_id` |
| `CancelScreenSequence` | `device_id` and the active `run_id` | `accepted` |

While a job runs, `moving` stays true, including holds. Ignore the position fields until it is false. An active `sequence` reports `run_id`, one-based `step`, `total`, `phase` (`moving` or `holding`) and `cancel_requested`. Otherwise it is null. The daemon rejects out-of-range steps and runs whose confirmed starting coordinates have changed.

Wrap all write methods in `Guarded`. Build the guard from `GetDaemonInfo` using its `version` for `client_version` and copying `protocol_version` and `instance_id` unchanged.

```json
{"method":"Guarded","params":{"guard":{"client_version":"<version>","protocol_version":1,"instance_id":"<instance_id>"},"request":{"method":"SetScreenPosition","params":{"angle":30}}}}
```

Move and calibration requests return when the daemon accepts the job. While it runs, starting another job fails with "The screen is already moving". Poll `GetScreenPosition` until `moving` is false. If `last_error` is set at that point, the job failed. The original three methods accept an optional `device_id`. The two sequence methods require one. All motor operations require a single connected controller because the daemon keeps one position file. Replacing the controller while the daemon is running invalidates the tracked position. After a restart, the first controller can inherit the previous position. Recalibrate if it changed while the daemon was stopped.

### Limitations

- `hs2-motor` connects only to the user service's socket, so it cannot control the screen while the system service runs.
- With more than one OLED Curve connected, `hs2-motor` fails with "No single HydroShift II OLED Curve LED device is connected".
- If a travel estimate is too short, `hs2-motor` returns while the screen is still moving. A command sent before the motor stops is then resent until the motor accepts it.
- There is no stop command. StopMotor exists in the driver, but nothing sends it.

## Hyprland rotation in desktop mode

In desktop mode the panel works as an extra monitor (see [Desktop display backends](desktop-backends.md)). Upstream `lianli-session` forced the panel output's transform to normal in its Hyprland backend.

The fork keeps the transform from your monitor rule. This affects every Lian Li panel in Hyprland desktop mode, but was only tried on the OLED Curve. On Hyprland 0.57 and newer, screencopy returns the rotated output's logical image, so the fork turns each captured frame back into the mode that lianli-session sets for the panel (1048x2288 on the OLED Curve) and remaps the damage rectangles. Earlier releases return frames already rotated for the panel, and the fork passes them through.

1. Find the panel's output name with `hyprctl monitors`. It is `LianLi-` followed by 24 hex digits.
2. Add a monitor rule. This example is for the OLED Curve. Hyprland 0.57 and newer read it from the Lua config:

   ```lua
   hl.monitor({
       output    = "LianLi-<24 hex digits>",
       mode      = "1048x2288@60",
       position  = "auto",
       scale     = 1,
       transform = 1,
   })
   ```

   Older releases read `hyprland.conf`:

   ```ini
   monitor = LianLi-<24 hex digits>, 1048x2288@60, auto, 1, transform, 1
   ```

   Copy the full output name and the mode from `hyprctl monitors`. lianli-session sets the panel's mode and scale 1 itself and checks that Hyprland accepted the mode, so keep the mode and scale as `hyprctl monitors` shows them; choose only the position and transform. Transforms 1 and 3 swap the desktop's width and height relative to the mode: the OLED Curve's 1048x2288 mode gives a landscape desktop, and a landscape mode, such as 1920x480 on the Universal Screen 8.8", gives a portrait one. Use whichever is the right way up for how the panel is mounted.
3. Restart the session helper. Do this after every transform change:

   ```bash
   systemctl --user restart lianli-session
   ```

Transforms 0-3 are supported. lianli-session does not support flipped transforms (4-7), so it replaces them with normal: the panel shows the desktop unrotated, as with transform 0 (portrait on the OLED Curve). Each time the stream starts, the session log has one warning: "Desktop capture does not support flipped transform N (...) on Hyprland output LianLi-...; streaming it unrotated". A rotation change that Hyprland reports while the panel streams stops the stream with "Owned output rotation changed during playback", or with "Flipped output transforms are not supported for desktop capture" if the new transform is flipped (4-7). Hyprland 0.56 and 0.57 releases do not report a change of the transform alone, which is one more reason to restart the session helper after changing it.

Hyprland git builds made between the screencopy change and the 0.57.0 version bump report 0.56 but already return logical images. On those builds, 180° turns and square panels stay unrotated; quarter turns on non-square panels, such as the OLED Curve's transforms 1 and 3, still work.

KDE Plasma (KWin) rotates the output itself and is not affected by this change. Set the rotation in KDE's display settings.

## Protocol notes for contributors

These notes come from USB captures of L-Connect 3 and from the code. "Provisional" marks details that a new capture still needs to confirm.

### Devices

| Part | USB ID | Notes |
|---|---|---|
| LCD, LCD mode | `1cbe:a068` | 1080x2288, encrypted WinUSB commands |
| LCD, desktop mode | `1a86:ad23` | 1048x2288 monitor |
| LED controller | `0416:8051` | RGB, pump and both screen motors; unencrypted 8-byte commands (RGB frames go out as three 64-byte packets) |

### Screen motor packets

Commands are 8 unencrypted bytes. Each reply is read as one 64-byte packet.

```text
50 MM DD SS SS SS SS VV   SetMotor
   MM  motor: 01 tilt, 02 height
   DD  direction: tilt 01 toward 0°, 02 toward 45°; height 01 up, 02 down
   SS  steps, u32 big-endian, relative to the current position
   VV  speed: 01 normal moves, 02 calibration
```

- Byte 0 of the reply echoes `50`.
- Byte 1 is `00` when the command was accepted. Otherwise it is the number of a motor that is still running, and the command was dropped.
- The firmware reports neither the position nor the end of a move.
- L-Connect resends a dropped command about every 2 s until it is accepted. The daemon resends every 0.5 s, for up to 25 s.
- The driver also defines StopMotor (`51 MM 00 00 00 00 00 00`), but nothing sends it.

L-Connect's calibrate button sent:

```text
50 01 01 0000013b 02   tilt toward 0°, 315 steps: overdrives into the end stop
50 02 02 00000708 02   height down, 1800 steps: overdrives into the bottom stop
50 02 01 000003d4 02   height up, 980 steps: busy until homing ends
```

One degree of tilt is 6 steps. In the capture, 1681 height steps at speed 1 finished within 6.2 s, and the 1800-step homing move at speed 2 within 8.6 s. The daemon's travel rates are lower bounds taken from these two moves. The capture has no tilt timing.

### LCD framing

3D themes use upstream's WinUSB framing. Each command is a 512-byte header:

- The first 500 plaintext bytes are DES-CBC encrypted (key and IV `slv3tuzx`, PKCS7), which gives 504 bytes.
- Bytes 510-511 are `A1 1A`.
- A payload, if any, follows the header.

Plaintext layout:

- byte 0: the command;
- bytes 2-3: `1A 6D`;
- bytes 4-7: a little-endian millisecond timestamp that must keep increasing;
- from byte 8: parameters.

Replies echo the command in byte 0.

| Command | Code | Parameters from byte 8 |
|---|---|---|
| GetH264Block | `11` | None. Reply bytes 8-11 (u32 BE) set the chunk size, up to 1 MiB. The driver uses 202,752 bytes when the reply is zero, too large or truncated. |
| FrameRate | `0F` | fps, one byte |
| PushPng | `66` | PNG length, u32 big-endian; the PNG follows |
| HideShowFrames | `68` | Four pairs of frame numbers (start, end), each number a big-endian u32. Unused pairs contain zeros. |
| StartPlay | `79` | Chunk length (u32 BE), is_last, play_count (1 on this screen), play_tick (u32 BE: the low 32 bits of .NET ticks at stream start); the H.264 chunk follows |
| QueryBlock | `7A` | None. Byte 8 of the reply is the decoder buffer level. |
| StopPlay | `7B` | None |

### 3D theme playback

The HS2 follows the upstream initialization sequence.

1. GetVer (`0A`)
2. WarnSwitch (`2E`) off
3. StopPlay
4. HideShowFrames
5. SetClock (`33`, mode 2)
6. StopClock (`34`), polled up to 40 times 50 ms apart, until reply bytes 8-9 are `FF FF`
7. ClearPng (`67`) twice
8. a black PushJpg (`65`)
9. GetH264Block

A failed HideShowFrames write is retried once. A second failure stops initialization. Each stream starts with StopPlay and FrameRate.

- **Video.** The daemon sends the original file at native FPS or a rate-converted copy at a lower cap. It rewinds the file on every loop. For Curve themes with active hide ranges it marks the final chunk of each pass, keeping the same play tick.
- **Buffer.** After each chunk, the daemon reads the buffer level from the chunk's reply or, failing that, sends QueryBlock. Above level 3 it polls QueryBlock every 50 ms until the level is 2 or lower, for at most 600 polls or 30 s.
- **Overlay.** About once a second, L-Connect sends FrameRate 25 and then PushPng with a full 1080x2288 transparent PNG that carries only the values. It does this even at buffer level 3-4. In the fork:
  - the `lcd-3d-overlay` worker thread renders a new PNG only when the values change, and offers the latest PNG every second;
  - the stream thread sends the FrameRate and PushPng pair between chunks and between QueryBlock polls, at most every 900 ms;
  - the FrameRate value is the theme's frame rate, rounded;
  - a newer overlay replaces one that has not been sent yet;
  - PNGs are limited to 1 MiB.

  A failed overlay that sent nothing is dropped and the video continues. If part of an overlay may have reached the panel, the daemon treats the stream as interrupted, as it does for a failed video chunk, and recreates the LCD within its usual retry limit.
- **Acks.** PushPng and FrameRate acks can arrive late, ahead of a QueryBlock reply, and their byte 8 is not a buffer level. The fork reads up to three replies and skips these acks. The examples below come from the fork's tests; the PushPng ack was captured from L-Connect at buffer level 3-4:

  ```text
  66 c8 bf b6 3b 08 00 00 01   PushPng ack
  0f c8 61 b9 3b 08 00 00 01   FrameRate ack
  7a c8 78 b8 3b 08 00 00 04   QueryBlock reply: level 4
  ```

- **HideShowFrames.** The Curve sender writes the cached X and Y coordinates as consecutive 32-bit values from byte 8. It clears the setting with four zero pairs. The daemon treats frame indices as zero-based with an inclusive end. When reducing FPS it converts the start and the boundary after the last hidden frame with the same nearest-frame rounding as the video filter. It drops intervals that have no surviving frame or would encode as the zero pair. It never wraps out-of-range indices into an earlier scene.

  On one Curve in USB LCD mode, an observer compared a reference disc in a 10-second video with a separate disc drawn by the overlay. Both disappeared together during seconds 2–4 and 6–8 at 25 fps and again at 15 fps. Both stayed visible after switching to a control theme without ranges. This was a visual check. Single-frame accuracy and the behavior of ranges beyond the last frame remain unverified.

### Theme files

- **Source folder.** The importer uses `template/3D*.template`, the matching `.cache` file and `video/<name>_*.h264`.
- **Videos.** In a video that starts with `lgbl`, only the first 2048 bytes are XOR-ed, with the same 8-byte key as upstream's `crypto::decrypt_lgbl`. The rest is plain 1080x2288 H.264 at 25 fps, already in the panel's native portrait orientation. `decrypt_lgbl` itself XORs the whole file, which is wrong for these videos.
- **Templates.** `.template` and `.cache` files are .NET BinaryFormatter (MS-NRBF) data, and the importer contains a reader for them. A template places modules on a 2288x1080 landscape canvas. Each module has:
  - a `Data` item, whose `m_data.DataName` names the metric (for example CPULOAD);
  - `Text` items for the label and unit;
  - optionally, a `StatuBar` filled with a gradient from `FrontColor` to `GradientColor`. The fork draws only the fill.
- **Cache.** The `.cache` holds pre-rendered sprites and the hidden frames:
  - `D3TextCache`: labels and units;
  - `D3Num3BitCache` and `D3Num4BitCache`: digits and the decimal point;
  - `HideFrames`.
- **Placement.** Landscape positions map to the portrait panel by a 90° clockwise rotation: a center at (x, y) lands near (1080 - y, x). Sprites are rotated to match. Each digit advances by its sprite length minus 6 px, as measured on L-Connect's overlays.

Each library folder holds:

- `video.h264`;
- `video.mp4`: the same stream, tagged with 90° display rotation for the template editor;
- `preview.jpg`;
- `sprites/{label,unit,digits3,digits4}/*.png`;
- `theme.json` (abbreviated example):

```json
{
  "version": 1, "id": "3D9tech", "name": "3D9tech", "fps": 25.0,
  "video": "video.h264", "video_mp4": "video.mp4", "preview": "preview.jpg",
  "hide_ranges": [], "labels": ["CPULOAD", "CPUTEMP"], "units": ["C", "PERCENT"],
  "slots": [{"metric": "CPULOAD", "label_center": [943, 348], "value_center": [864, 349], "unit_center": [772, 350]}]
}
```

A slot can also have `"bar": {"rect": [x, y, w, h], "from": [r, g, b], "to": [r, g, b]}`. All positions are panel pixels.

The daemon lists and plays only manifests that meet all of these:

- version 1;
- bare file names;
- at most four slots;
- positions inside the 1080x2288 panel.

Playback also needs a positive `fps`, the video file and every sprite the slots use. [The config entry](#the-config-entry) shows how an LCD entry names a theme.

### Tests and captures

`cargo test` runs the unit tests. The 3D theme tests that need private data are marked `#[ignore]`, so a plain `cargo test` skips them. To run them, point the variables at an imported theme library and at the decoded L-Connect captures:

```bash
HS2_3D_THEMES_DIR=/path/to/3d-themes HS2_CAPTURES_DIR=/path/to/captures \
  cargo test -p lianli-media --lib theme3d -- --ignored
```

- They expect 3D9tech, 3D12robotic and 3D13 in the library. The golden test also needs 3D7case and 3D8space.
- A test fails with "set HS2_3D_THEMES_DIR" or "set HS2_CAPTURES_DIR" when its variable is missing. The golden test fails when a capture file is missing.
- **Overlay golden test** (`overlay_matches_lconnect_goldens` in `crates/lianli-media/src/theme3d.rs`): compares rendered overlays with three decoded L-Connect overlays (3D9tech at 58, 3D7case and 3D8space at 71) and allows 0.5% of pixels to differ. The capture file names, relative to `HS2_CAPTURES_DIR`, are listed in `GOLDENS`.
- **Importer tests:** `HS2_LCONNECT_DIR=/path/to/hydroshift-ii-oled-curve python3 -m pytest tools/hs2-3d-import`. They need pytest, Pillow, ffmpeg and ffprobe. Without `HS2_LCONNECT_DIR`, the tests that import themes are skipped. They expect 3D9tech, 3D12robotic, 3D13 and 3Dflower in that folder, plus 3D2 and 3D4 for the check that themes without their own video are skipped. A test whose theme templates are missing is skipped with a message that names them. If a template is there but its theme was not imported, for example because its video is missing, the test fails with "`<id>` was not imported".

To confirm a provisional detail:

1. Stop lianli-daemon.
2. Capture L-Connect 3 with usbmon, for example in a Windows VM with the AIO passed through.
3. Tell the LCD and the LED controller apart by USB address.
4. Decrypt each LCD header as described under [LCD framing](#lcd-framing).
5. Before you move the screen on Linux again, run `hs2-motor calibrate`, because L-Connect 3 may have moved it.

usbmon can truncate large transfers such as video chunks.

| Provisional detail | Code | What to capture |
|---|---|---|
| Number formatting, switch from KB/s to MB/s | `format_value` in `crates/lianli-media/src/theme3d.rs` | A theme set to show UPSPEED, while uploading across 1 MB/s |
| Choice of 3- or 4-digit set, 4-digit spacing | `digit_set_for`, `DIGIT_OVERLAP` | A value with four digits, such as a fan speed above 1000 RPM |
| HideShowFrames timing | `hide_show_frames_header_winusb` in `crates/lianli-devices/src/crypto.rs` | Compare the first and last hidden frame with a numbered source at native and reduced FPS over three loops. Check that the next theme starts with its readings visible. |
| Motor travel rates | `MOVE_STEPS_PER_SECOND`, `CALIBRATE_STEPS_PER_SECOND` in `crates/lianli-devices/src/winusb/hs2_oled_led/motor.rs` | L-Connect resending a tilt command while the tilt motor is busy |

Do not publish raw captures: they contain Lian Li's content.

## Reporting problems

Open an issue at <https://github.com/Str-Ale/lian-li-linux/issues>, because upstream does not ship these features. Report upstream only if the problem also happens with an upstream build.

Include:

- the fork revision (`pacman -Q lianli-linux-str-ale-git` on Arch or `git rev-parse --short HEAD` in a source checkout), the feature, and whether the LCD was in LCD or desktop mode;
- for 3D themes: the theme ID, the importer's output and the **Value** settings;
- for motors: the command you ran, and `hs2-motor status` before and after;
- for rotation: the Hyprland version and your monitor rule;
- logs:
  - `journalctl --user -u lianli-daemon -b`, or `sudo journalctl -u lianli-daemon-system -b` for the system service;
  - in desktop mode, also `journalctl --user -u lianli-session.service`;
- a diagnostic export (see [Exporting a diagnostic report](troubleshooting.md#exporting-a-diagnostic-report)).

Do not attach L-Connect files, your theme library or raw USB captures.
