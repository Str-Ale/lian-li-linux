#!/usr/bin/env bash
set -euo pipefail
if (( EUID == 0 || $# > 1 )); then
    echo 'Run as the desktop user for the user service.' >&2
    exit 1
fi
case ${1:-all} in
    scarlet-oath|sundiver) titles=("$1") ;;
    all) titles=(scarlet-oath sundiver) ;;
    *) echo 'Usage: bash Install-Lighting.sh [scarlet-oath|sundiver|all]' >&2; exit 1 ;;
esac
root=${XDG_CONFIG_HOME:-"$HOME/.config"}
[[ $root = /* ]] || { echo 'Use an absolute XDG_CONFIG_HOME.' >&2; exit 1; }
library="$root/lianli/3d-themes"
cd -- "$(dirname -- "$0")"
declare -A streams=(
    [scarlet-oath]=57fcd306d4d8f38843af41c5158dc171b9f09e73da7a1bb0064df326250b6810
    [sundiver]=c9228578ed38e74928946203a76febf8417ee11d891b3b3d91df5bd81856a33e
)
declare -A cues=(
    [scarlet-oath]=bbdc241acea57beb3b501df38e995f193d0bdf36f831960d257b70c28f702ff1
    [sundiver]=018c6dfc2cd70a90452db2aefbe7114434c505ead1d4c44ce07b5cb4f4d87b8a
)
found=0
pending=()
for title in "${titles[@]}"; do
    printf '%s  %s\n' "${cues[$title]}" "$title/lighting.json" | sha256sum --check --status - ||
        { echo "Unexpected lighting track for $title." >&2; exit 1; }
    for name in "$title" "$title-cinema"; do
        folder="$library/$name"
        [[ -e $folder || -L $folder ]] || continue
        [[ -d $folder && ! -L $folder && -f $folder/theme.json && -f $folder/video.h264 && ! -L $folder/video.h264 ]] ||
            { echo "Check the installed $name folder." >&2; exit 1; }
        video=$(sha256sum < "$folder/video.h264")
        [[ ${video%% *} = "${streams[$title]}" ]] ||
            { echo "The $name video differs from this track. No files changed." >&2; exit 1; }
        found=1
        file="$folder/lighting.json"
        if [[ -e $file || -L $file ]]; then
            if [[ ! -L $file && -f $file ]] && cmp -s -- "$file" "$title/lighting.json"; then
                printf 'Already present in %s\n' "$name"
                continue
            fi
            echo "Keeping the existing $name lighting file. No files changed." >&2
            exit 1
        fi
        pending+=("$name")
    done
done
if (( ! found )); then
    echo 'No matching themes in this user library. Install the original themes first.' >&2
    exit 1
fi
for name in "${pending[@]}"; do
    folder="$library/$name"
    stage=$(mktemp -- "$folder/.lighting.XXXXXXXX")
    trap 'unlink -- "$stage"' EXIT
    cat -- "${name%-cinema}/lighting.json" > "$stage"
    ln -T -- "$stage" "$folder/lighting.json"
    unlink -- "$stage"
    trap - EXIT
    printf 'Added lighting to %s\n' "$name"
done
echo 'In the updated fork, refresh the 3D theme list and select the lighting devices. Save all to apply.'
