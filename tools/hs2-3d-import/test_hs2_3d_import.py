import json
import os
import subprocess
import sys
from pathlib import Path

import pytest
from PIL import Image

sys.path.insert(0, str(Path(__file__).parent))
from hs2_3d_import import main, rot_centre, rot_rect  # noqa: E402

LCONNECT = os.environ.get("HS2_LCONNECT_DIR", "")


@pytest.fixture(scope="module")
def library(tmp_path_factory):
    if not LCONNECT or not Path(LCONNECT, "template").is_dir():
        pytest.skip("set HS2_LCONNECT_DIR to L-Connect's hydroshift-ii-oled-curve folder")
    dest = tmp_path_factory.mktemp("themes")
    assert main(["--source", LCONNECT, "--dest", str(dest)]) == 0
    return dest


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


def test_imports_all_video_themes(library):
    ids = sorted(p.name for p in library.iterdir())
    assert len(ids) == 15 and "3D2" not in ids and "3D4" not in ids
    m = json.loads((library / "3D9tech" / "theme.json").read_text())
    assert m["version"] == 1 and m["fps"] == 25
    assert [s["metric"] for s in m["slots"]] == ["CPULOAD"]
    assert "UPSPEED" in m["labels"] and "PERCENT" in m["units"]
    assert (library / "3D9tech" / "video.h264").read_bytes()[:4] == b"\x00\x00\x00\x01"


def test_cacheless_theme_has_no_slots(library):
    m = json.loads((library / "3D13" / "theme.json").read_text())
    assert m["slots"] == [] and m["labels"] == [] and m["units"] == []


def test_flower_hide_ranges_and_robotic_bar(library):
    flower = json.loads((library / "3Dflower" / "theme.json").read_text())
    assert flower["hide_ranges"] == [[150, 308], [455, 569]]
    assert [s["metric"] for s in flower["slots"]] == ["CPUTEMP", "GPUTEMP"]
    bar = json.loads((library / "3D12robotic" / "theme.json").read_text())["slots"][0]["bar"]
    assert bar["from"] == [0xF9, 0xE0, 0x1A] and bar["to"] == [0xFF, 0x2F, 0x05]
    assert bar["rect"][2] == 30 and bar["rect"][3] == 495


def test_slot_centres_follow_layout_rule(library):
    slot = json.loads((library / "3D9tech" / "theme.json").read_text())["slots"][0]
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
    out = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
         "stream=width,height:stream_side_data=rotation", "-of", "json",
         library / "3D9tech" / "video.mp4"],
        capture_output=True, text=True, check=True).stdout
    assert '"width": 1080' in out and "rotation" in out
    assert (library / "3D9tech" / "preview.jpg").stat().st_size > 0


def test_sprites_are_portrait(library):
    assert Image.open(library / "3D9tech/sprites/label/CPULOAD.png").size == (85, 266)
    assert (library / "3D9tech/sprites/unit/PERCENT.png").is_file()
    assert (library / "3D9tech/sprites/digits3/dot.png").is_file()


def test_rerun_is_idempotent(library):
    first = (library / "3D9tech" / "theme.json").read_text()
    assert main(["--source", LCONNECT, "--dest", str(library)]) == 0
    assert (library / "3D9tech" / "theme.json").read_text() == first
    assert not list(library.glob("*.tmp")) and not list(library.glob("*.old"))
