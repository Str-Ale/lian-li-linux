# OLED theme lighting

The HydroShift II OLED Curve can extend a movie's colors onto selected LEDs. Each lighting track belongs to one film. The LCD configuration stores your device choices, so a download cannot select a device for you.

**Experimental.** Scarlet Oath Cinema ran on one OLED Curve with its 45-LED ring and two banks of three wired SL-Infinity fans. The other tracks passed offline checks. Display latency and ring orientation depend on the setup. Both films contain flashes.

Get the [Scarlet Oath pack, lighting tracks and two RGB preview videos](https://github.com/Str-Ale/lian-li-linux/releases/tag/scarlet-oath-1) and the [Sundiver pack](https://github.com/Str-Ale/lian-li-linux/releases/tag/sundiver-1). The RGB videos simulate the case lighting. The live readings in the panel previews are simulated too.

| Film | Length | Moments to watch |
| --- | --- | --- |
| Scarlet Oath | 50 s | Moonlit blue, a gold sweep into red at 15 s, awakening at 30 s, red left and blue right at 38.76 s, cool rain at 43.76 s |
| Sundiver | 100 s | Amber through the belt, turquoise at the sea near 20 s, solar fire at 45 s, violet and cyan at 70 s, homeward around 95 s |

## Add the tracks

Use a matching fork GUI and daemon with theme lighting, the OLED in USB LCD mode and **Use H.264** enabled on the **Devices** page. Install the original theme pack first. Either the live edition or Cinema works.

For the user service, switch away from the title being updated. Extract `Theme-Lighting-Tracks.tar.gz` and open the `hs2-theme-lighting` folder, or open `tools/hs2-theme-lighting` in the checkout. Run the installer from there.

```bash
bash ./Install-Lighting.sh
```

To install one title, add `scarlet-oath` or `sundiver` as the argument. The installer checks both the track and raw video against their expected SHA-256 hashes before adding missing files. It looks in `$XDG_CONFIG_HOME/lianli/3d-themes` or the default `~/.config/lianli/3d-themes`. It skips missing editions, keeps identical files and stops if a different track is already present. It only adds `lighting.json` to matching theme folders. It leaves the service, configuration, original video and overlay files alone.

## First playback

1. In **RGB**, enable lighting. Exclude the desired devices from Quick Sync and save a normal effect for each. This is the effect to return to when playback ends.
2. In **LCD**, open **3D theme**, click **Refresh** and select the film.
3. Under **Follow theme lighting · Experimental**, select the OLED ring. Start with **Left to right**, 65% brightness, a zero delay and a zero ring offset. Click **Save all**.
4. For two fan banks, select **Left only** on the left bank and **Right only** on the right. For a row across the case choose **Left to right** or **Right to left**. Save again.
5. During Scarlet Oath's split at 38.76 s, adjust **Ring offset in LEDs** from 0 to 44 to rotate the seam. Reverse the position if the colors face the wrong way. At the transition into rain, add delay if a device changes early or subtract delay if it changes late. The range is −2,000 to +2,000 ms in 10 ms steps. Allow for a playback restart after saving.

Each video on the same LCD remembers its devices, position, brightness, delay and ring offset after **Save all**. New titles start with lighting off. To copy settings between videos, [save and apply a lighting preset](https://github.com/Str-Ale/lian-li-linux/blob/main/docs/hs2-oled-curve.md#theme-lighting). Clear all device checkboxes and **Save all** to turn lighting off for that video. A missing or invalid track leaves the film playable.

## What follows the screen

- The HS2 software RGB path addresses 45 ring LEDs. Supported wired streaming devices use the same moving light cues. They sample the current phase up to 20 times per second and skip duplicate colors.
- The wired SL-Infinity hub uses static colors per fan. It changes them at scene markers, so the hub can finish each group of USB commands. Several ports can change at slightly different times. A single fan in **Left to right** mode samples the midpoint.
- Use separate, saved effects on unmerged devices. Quick Sync, motherboard control, OpenRGB and thermal alerts take priority. Wireless devices and controllers that only accept preloaded animations are excluded.
- The H.264 file transfer starts the clock on the first successful chunk. Each rewind provides a new timing reference. Over the next five seconds the lights can speed up or slow down by up to 5% to absorb a small error. Short films use a shorter correction window. Larger errors reset the estimate at the boundary. Late updates sample the current scene, skipping missed frames.
- The panel reports buffer status without a display timestamp. The software cannot measure when an LED physically changes. **Delay** compensates for a consistent difference. The OLED keeps its own pace, independent of the fan worker. A hold, two seconds without progress, or retirement of the player releases the lighting override. Another active RGB controller retains priority.

## Author a track

Put a regular file called `lighting.json` beside `theme.json` and `video.h264` in each edition. The file must be at most 64 KiB. Symlinks are ignored. This four-second example fades between two palettes while the fan groups change once at the midpoint.

```json
{
  "version": 1,
  "fps": 25,
  "frames": 100,
  "cues": [
    {"frame": 0, "left": [8,32,190], "right": [0,145,255], "scene": [[8,32,190],[0,145,255]]},
    {"frame": 50, "left": [255,5,15], "right": [0,145,255], "scene": [[255,5,15],[0,145,255]], "beam": {"x": 750, "color": [255,165,45]}}
  ]
}
```

Use an integer `fps` from 1 to 30 matching the theme and the movie's exact `frames` count. The accepted duration is 2 to 3,600 seconds. Supply 1 to 512 strictly increasing, zero-based cues within the movie. Frame zero must include a `scene`. All colors are RGB triples using integers from 0 to 255.

The renderer blends `left` and `right` between cues, including the final transition back to frame zero. An optional `beam` adds a moving highlight. Its `x` runs from 0 at the left edge to 1000 at the right, with −500 to 1500 available for offscreen travel. A `scene` supplies the pair of colors held by native fan groups until the next marker. Keep those markers at least two seconds apart, including across the loop seam.
