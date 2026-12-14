import io
import json
import os
import subprocess
import sys
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

import pytest
from PIL import Image

sys.path.insert(0, str(Path(__file__).parent))
from hs2_3d_import import Obj, main, rgb, rot_centre, rot_rect, simplify  # noqa: E402

LCONNECT = os.environ.get("HS2_LCONNECT_DIR", "")


@pytest.fixture(scope="module")
def run(tmp_path_factory):
    if not LCONNECT or not Path(LCONNECT, "template").is_dir():
        pytest.skip("set HS2_LCONNECT_DIR to L-Connect's hydroshift-ii-oled-curve folder")
    dest = tmp_path_factory.mktemp("themes")
    out, err = io.StringIO(), io.StringIO()
    with redirect_stdout(out), redirect_stderr(err):
        status = main(["--source", LCONNECT, "--dest", str(dest)])
    assert status == 0, err.getvalue()
    return dest, out.getvalue().splitlines(), err.getvalue()


@pytest.fixture(scope="module")
def library(run):
    return run[0]


def require(*theme_ids):
    missing = [t for t in theme_ids if not Path(LCONNECT, "template", f"{t}.template").is_file()]
    if missing:
        pytest.skip(f"needs {', '.join(missing)} in HS2_LCONNECT_DIR")


def imported(library, *theme_ids):
    require(*theme_ids)
    for theme_id in theme_ids:
        assert (library / theme_id / "theme.json").is_file(), f"{theme_id} was not imported"
    return [library / theme_id for theme_id in theme_ids]


def test_only_rendered_gradients_require_explicit_colors():
    color = Obj("System.Drawing.Color")
    color.update(state=1, knownColor=141, value=0)
    named = simplify(color)
    with pytest.raises(ValueError, match="ARGB"):
        rgb(named)
    color.update(state=2, knownColor=0, value=0xFF123456)
    assert rgb(simplify(color)) == [18, 52, 86]


def test_rotation_helpers():
    # centre - size // 2 must land the sprite's landscape top edge on `top`, for odd sizes too
    assert rot_centre(350, 273, 70) == (772, 350)
    assert rot_centre(348, 94, 85) == (943, 348)
    assert rot_rect(118, 87, 484, 287) == (1080 - 87 - 287, 118, 287, 484)


@pytest.mark.parametrize("with_template_dir", [False, True])
def test_source_without_templates_fails_clearly(tmp_path, capsys, with_template_dir):
    source = tmp_path / "wrong-folder"
    source.mkdir()
    if with_template_dir:
        (source / "template").mkdir()
    dest = tmp_path / "themes"
    assert main(["--source", str(source), "--dest", str(dest)]) == 1
    assert f"no 3D*.template files under {source / 'template'}" in capsys.readouterr().err
    assert not dest.exists()


def test_imports_all_video_themes(run):
    library, _, errors = run
    assert not errors, errors
    videos = [path.name.lower() for path in Path(LCONNECT, "video").glob("*.h264")]
    with_video = {
        path.stem
        for path in Path(LCONNECT, "template").glob("3D*.template")
        if any(name.startswith(path.stem.lower() + "_") for name in videos)
    }
    assert with_video <= {path.name for path in library.iterdir()}


def test_themes_without_their_own_video_are_skipped(run):
    library, printed, _ = run
    require("3D2", "3D4")
    for theme_id in ("3D2", "3D4"):
        assert f"{theme_id}: skipped (no video)" in printed
        assert not (library / theme_id).exists()


def test_tech_manifest_and_plain_video(library):
    [tech] = imported(library, "3D9tech")
    m = json.loads((tech / "theme.json").read_text())
    assert m["version"] == 1 and m["fps"] == 25
    assert [s["metric"] for s in m["slots"]] == ["CPULOAD"]
    assert "UPSPEED" in m["labels"] and "PERCENT" in m["units"]
    assert (tech / "video.h264").read_bytes()[:4] == b"\x00\x00\x00\x01"


def test_cacheless_theme_has_no_slots(library):
    [cacheless] = imported(library, "3D13")
    m = json.loads((cacheless / "theme.json").read_text())
    assert m["slots"] == [] and m["labels"] == [] and m["units"] == []


def test_flower_hide_ranges_and_robotic_bar(library):
    flower_dir, robotic_dir = imported(library, "3Dflower", "3D12robotic")
    flower = json.loads((flower_dir / "theme.json").read_text())
    assert flower["hide_ranges"] == [[150, 308], [455, 569]]
    assert [s["metric"] for s in flower["slots"]] == ["CPUTEMP", "GPUTEMP"]
    bar = json.loads((robotic_dir / "theme.json").read_text())["slots"][0]["bar"]
    assert bar["from"] == [0xF9, 0xE0, 0x1A] and bar["to"] == [0xFF, 0x2F, 0x05]
    assert bar["rect"][2] == 30 and bar["rect"][3] == 495


def test_slot_centres_follow_layout_rule(library):
    [tech] = imported(library, "3D9tech")
    slot = json.loads((tech / "theme.json").read_text())["slots"][0]
    # module (118, 87) in the 2288x1080 landscape space; posX is an item's centre, posY its
    # top. Label 85 px tall at posX 230/posY 7, digits 110 px at 231/74, unit 70 px at 232/186.
    # These match the sprite positions in L-Connect's own 3D9tech overlay to the pixel.
    assert slot["label_center"] == [1080 - (87 + 7) - 43, 118 + 230]
    assert slot["value_center"] == [1080 - (87 + 74) - 55, 118 + 231]
    assert slot["unit_center"] == [1080 - (87 + 186) - 35, 118 + 232]


def test_manifests_stay_inside_panel(library):
    for path in library.glob("*/theme.json"):
        m = json.loads(path.read_text())
        assert len(m["slots"]) <= 4
        for s in m["slots"]:
            for key in ("label_center", "value_center", "unit_center"):
                assert 0 <= s[key][0] <= 1080 and 0 <= s[key][1] <= 2288


def test_mp4_decodes_landscape(library):
    [tech] = imported(library, "3D9tech")
    out = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
         "stream=width,height:stream_side_data=rotation", "-of", "json",
         tech / "video.mp4"],
        capture_output=True, text=True, check=True).stdout
    assert '"width": 1080' in out and "rotation" in out
    assert (tech / "preview.jpg").stat().st_size > 0


def test_sprites_are_portrait(library):
    [tech] = imported(library, "3D9tech")
    assert Image.open(tech / "sprites/label/CPULOAD.png").size == (85, 266)
    assert (tech / "sprites/unit/PERCENT.png").is_file()
    assert (tech / "sprites/digits3/dot.png").is_file()


def test_rerun_is_idempotent(library):
    [tech] = imported(library, "3D9tech")
    first = (tech / "theme.json").read_text()
    assert main(["--source", LCONNECT, "--dest", str(library)]) == 0
    assert (tech / "theme.json").read_text() == first
    assert not list(library.glob("*.tmp")) and not list(library.glob("*.old"))
