#!/usr/bin/python3
"""Import L-Connect HydroShift II OLED Curve 3D themes into the lianli 3d-themes library."""
import argparse
import io
import json
import os
import shutil
import struct
import subprocess
import sys
from pathlib import Path

from PIL import Image

PRIM = {1: "?", 2: "B", 6: "d", 7: "h", 8: "i", 9: "q", 10: "b", 11: "f",
        12: "q", 13: "q", 14: "H", 15: "I", 16: "Q"}


class Ref:
    def __init__(self, idref):
        self.idref = idref


class Nulls:
    def __init__(self, n):
        self.n = n


class Obj(dict):
    """A deserialized class instance: dict of members plus its type name."""
    def __init__(self, cls):
        super().__init__()
        self.cls = cls


class Reader:
    def __init__(self, data):
        self.d = data
        self.p = 0
        self.objs = {}
        self.meta = {}      # object id -> (class name, member names, types, extra)
        self.libs = {}

    def take(self, n):
        b = self.d[self.p:self.p + n]
        if len(b) < n:
            raise EOFError(f"truncated at {self.p}")
        self.p += n
        return b

    def u8(self):
        return self.take(1)[0]

    def i32(self):
        return struct.unpack("<i", self.take(4))[0]

    def lps(self):
        n = shift = 0
        while True:
            b = self.u8()
            n |= (b & 0x7F) << shift
            shift += 7
            if not b & 0x80:
                break
        return self.take(n).decode("utf-8", "replace")

    def prim(self, t):
        if t == 18:
            return self.lps()
        if t == 5:              # Decimal as string
            return self.lps()
        if t == 3:              # Char: one UTF-8 sequence
            b = self.u8()
            n = 1 if b < 0x80 else 2 if b < 0xE0 else 3 if b < 0xF0 else 4
            return bytes([b]).decode() if n == 1 else (bytes([b]) + self.take(n - 1)).decode("utf-8", "replace")
        if t == 17:
            return None
        fmt = PRIM[t]
        return struct.unpack("<" + fmt, self.take(struct.calcsize(fmt)))[0]

    def class_info(self):
        oid = self.i32()
        name = self.lps()
        n = self.i32()
        return oid, name, [self.lps() for _ in range(n)]

    def member_types(self, n):
        bt = [self.u8() for _ in range(n)]
        extra = []
        for t in bt:
            if t in (0, 7):
                extra.append(self.u8())
            elif t == 3:
                extra.append(self.lps())
            elif t == 4:
                extra.append((self.lps(), self.i32()))
            else:
                extra.append(None)
        return bt, extra

    def read_members(self, oid, name, names, bt, extra):
        obj = Obj(name)
        self.objs[oid] = obj
        for m, t, x in zip(names, bt, extra):
            if t == 0:
                obj[m] = self.prim(x)
            else:
                v = self.record()
                if isinstance(v, Nulls):
                    v = None
                obj[m] = v
        return obj

    def record(self):
        rt = self.u8()
        if rt == 0:
            self.take(16)
            return self.record()
        if rt == 12:
            lid = self.i32()
            self.libs[lid] = self.lps()
            return self.record()
        if rt == 5 or rt == 4:
            oid, name, names = self.class_info()
            bt, extra = self.member_types(len(names))
            if rt == 5:
                self.i32()
            self.meta[oid] = (name, names, bt, extra)
            return self.read_members(oid, name, names, bt, extra)
        if rt == 3 or rt == 2:
            oid, name, names = self.class_info()
            if rt == 3:
                self.i32()
            bt, extra = [2] * len(names), [None] * len(names)
            self.meta[oid] = (name, names, bt, extra)
            return self.read_members(oid, name, names, bt, extra)
        if rt == 1:
            oid = self.i32()
            mid = self.i32()
            name, names, bt, extra = self.meta[mid]
            return self.read_members(oid, name, names, bt, extra)
        if rt == 6:
            oid = self.i32()
            s = self.lps()
            self.objs[oid] = s
            return s
        if rt == 8:
            return self.prim(self.u8())
        if rt == 9:
            return Ref(self.i32())
        if rt == 10:
            return None
        if rt == 13:
            return Nulls(self.u8())
        if rt == 14:
            return Nulls(self.i32())
        if rt == 11:
            return StopIteration
        if rt == 15:
            oid = self.i32()
            n = self.i32()
            t = self.u8()
            if t == 2:
                v = bytes(self.take(n))
            else:
                v = [self.prim(t) for _ in range(n)]
            self.objs[oid] = v
            return v
        if rt in (16, 17):
            oid = self.i32()
            n = self.i32()
            arr = []
            self.objs[oid] = arr
            self.fill(arr, n, None)
            return arr
        if rt == 7:
            oid = self.i32()
            kind = self.u8()
            rank = self.i32()
            lengths = [self.i32() for _ in range(rank)]
            if kind in (3, 4, 5):
                [self.i32() for _ in range(rank)]
            t = self.u8()
            x = None
            if t in (0, 7):
                x = self.u8()
            elif t == 3:
                x = self.lps()
            elif t == 4:
                x = (self.lps(), self.i32())
            total = 1
            for n in lengths:
                total *= n
            arr = []
            self.objs[oid] = arr
            if t == 0:
                arr.extend(bytes(self.take(total)) if x == 2 else [self.prim(x) for _ in range(total)])
            else:
                self.fill(arr, total, None)
            return arr
        raise ValueError(f"unknown record type {rt} at offset {self.p - 1}")

    def fill(self, arr, n, _):
        while len(arr) < n:
            v = self.record()
            if isinstance(v, Nulls):
                arr.extend([None] * v.n)
            else:
                arr.append(v)

    def parse(self):
        root = None
        while self.p < len(self.d):
            v = self.record()
            if v is StopIteration:
                break
            if root is None:
                root = v
        return root


def resolve(v, objs, seen=None):
    """Replace Refs with the referenced objects (shared objects stay shared)."""
    if seen is None:
        seen = set()
    if isinstance(v, Ref):
        return resolve(objs.get(v.idref), objs, seen)
    if isinstance(v, Obj):
        if id(v) in seen:
            return v
        seen.add(id(v))
        for k in list(v):
            v[k] = resolve(v[k], objs, seen)
        return v
    if isinstance(v, list):
        if id(v) in seen:
            return v
        seen.add(id(v))
        for i, x in enumerate(v):
            v[i] = resolve(x, objs, seen)
        return v
    return v


H = 1080
KEY = b"lgbm9lgb"
UNITS = {"%", "C", "F", "GB", "GHZ", "MHZ", "KB-S", "MB-S", "RPM", "V", "W"}


def member_name(name):
    name = name.rsplit("<", 1)[-1]
    return name.removesuffix(">k__BackingField").strip("<>")


def simplify(v, stack=()):
    """Turn .NET collections into plain Python values, keeping bitmaps as bytes."""
    if isinstance(v, Obj):
        if id(v) in stack:
            return None
        stack = stack + (id(v),)
        c = v.cls
        if c.startswith("System.Drawing.Bitmap") and isinstance(v.get("Data"), (bytes, list)):
            return {"$bitmap": bytes(v["Data"])}
        if c.startswith("System.Collections.Generic.Dictionary"):
            pairs = v.get("KeyValuePairs") or []
            return {str(simplify(p.get("key"), stack)): simplify(p.get("value"), stack)
                    for p in pairs if isinstance(p, Obj)}
        if c.startswith("System.Collections.Generic.List") and "_items" in v:
            items = v["_items"] or []
            return [simplify(x, stack) for x in items[:v.get("_size", len(items))]]
        if c == "System.Drawing.Color":
            if v.get("state", 2) != 2:
                return {"$unsupportedColor": True}
            return {"argb": (v.get("value") or 0) & 0xFFFFFFFF}
        d = {"$type": c.split(",")[0]}
        for k, x in v.items():
            d[member_name(k)] = simplify(x, stack)
        return d
    if isinstance(v, list):
        return [simplify(x, stack) for x in v]
    return v


def load_nrbf(path):
    r = Reader(Path(path).read_bytes())
    return simplify(resolve(r.parse(), r.objs))


def rot_centre(cx, top, sprite_h):
    # The compositor draws a sprite at centre - size // 2, which puts its landscape top on `top`.
    return (H - top - (sprite_h + 1) // 2, cx)


def rot_rect(x, y, w, h):
    return (H - y - h, x, h, w)


def decrypt_video(data):
    if data[:4] != b"lgbl":
        return data
    head = bytes(b ^ KEY[i % len(KEY)] for i, b in enumerate(data[:2048]))
    return head + data[2048:]


def find_video(template, source_dir):
    video_dir = Path(source_dir) / "video"
    prefix = (template.get("name") or "").lower() + "_"
    path = template.get("videoPath")
    if path:
        base = path.replace("\\", "/").rsplit("/", 1)[-1]
        # 3D2 and 3D4 point at generic files like 2.h264 that are not theirs
        if base.lower().startswith(prefix) and (video_dir / base).is_file():
            return video_dir / base
    if video_dir.is_dir():
        for f in sorted(video_dir.iterdir()):
            if f.name.lower().startswith(prefix) and f.suffix.lower() == ".h264":
                return f
    return None


def norm_unit(text):
    return str(text).upper().replace(" ", "").replace("/", "-")


def unit_file_key(key):
    return "PERCENT" if key == "%" else key


def bitmap_image(entry):
    return Image.open(io.BytesIO(entry["$bitmap"]))


def save_rotated(entry, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    bitmap_image(entry).transpose(Image.Transpose.ROTATE_270).save(path, "PNG")


def write_sprites(cache, out):
    labels, units = [], []
    for key, entry in (cache.get("D3TextCache") or {}).items():
        if key.upper() in UNITS:
            name = unit_file_key(key.upper())
            units.append(name)
            save_rotated(entry, out / "sprites" / "unit" / f"{name}.png")
        else:
            labels.append(key)
            save_rotated(entry, out / "sprites" / "label" / f"{key}.png")
    for cache_key, folder in (("D3Num3BitCache", "digits3"), ("D3Num4BitCache", "digits4")):
        for key, entry in (cache.get(cache_key) or {}).items():
            save_rotated(entry, out / "sprites" / folder / f"{'dot' if key == '.' else key}.png")
    return labels, units


def sprite_size(cache, table, key):
    entry = (cache.get(table) or {}).get(key)
    return bitmap_image(entry).size if entry else (0, 0)


def rgb(color):
    if color and color.get("$unsupportedColor"):
        raise ValueError("Bar gradients require explicit ARGB colors")
    argb = (color or {}).get("argb", 0)
    return [(argb >> 16) & 0xFF, (argb >> 8) & 0xFF, argb & 0xFF]


def module_slot(module, cache):
    data = text_items = bar = None
    texts = []
    for item in module["GraphList"]["Collection`1+items"]:
        kind = item.get("TypeName")
        if kind == "Data" and data is None:
            data = item
        elif kind == "Text":
            texts.append(item)
        elif kind == "StatuBar" and bar is None:
            bar = item
    if data is None:
        return None
    metric = data["m_data"]["DataName"]
    unit_item = next((t for t in texts if norm_unit(t["m_data"]["_Value"]) in UNITS), None)
    label_item = next((t for t in texts if t is not unit_item), None)

    def centre(item, sprite_h):
        return list(rot_centre(module["X"] + item["posX"], module["Y"] + item["posY"], sprite_h))

    label_h = sprite_size(cache, "D3TextCache", metric)[1]
    value_h = sprite_size(cache, "D3Num3BitCache", "8")[1]
    value_center = centre(data, value_h)
    slot = {
        "metric": metric,
        "label_center": centre(label_item, label_h) if label_item else value_center,
        "value_center": value_center,
        "unit_center": value_center,
    }
    if unit_item:
        unit_key = norm_unit(unit_item["m_data"]["_Value"])
        slot["unit_center"] = centre(unit_item, sprite_size(cache, "D3TextCache", unit_key)[1])
    if bar:
        rect = rot_rect(module["X"] + bar["posX"], module["Y"] + bar["posY"],
                        bar["width"], bar["height"])
        slot["bar"] = {"rect": list(rect), "from": rgb(bar["FrontColor"]),
                       "to": rgb(bar["GradientColor"])}
    return slot


def run_ffmpeg(*args):
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", *args], check=True, timeout=180)


def import_theme(template_path, source_dir, dest_dir):
    template_path = Path(template_path)
    template = load_nrbf(template_path)
    video = find_video(template, source_dir)
    if video is None:
        return None
    theme_id = template_path.stem
    dest_dir = Path(dest_dir)
    tmp = dest_dir / f"{theme_id}.tmp"
    shutil.rmtree(tmp, ignore_errors=True)
    tmp.mkdir(parents=True)

    (tmp / "video.h264").write_bytes(decrypt_video(video.read_bytes()))
    run_ffmpeg("-display_rotation", "90", "-r", "25", "-i", str(tmp / "video.h264"),
               "-c", "copy", str(tmp / "video.mp4"))
    run_ffmpeg("-ss", "2", "-i", str(tmp / "video.mp4"), "-frames:v", "1",
               "-vf", "scale=572:270", str(tmp / "preview.jpg"))

    labels, units, slots, hide = [], [], [], set()
    cache_path = template_path.with_suffix(".cache")
    if cache_path.is_file():
        cache = load_nrbf(cache_path)
        labels, units = write_sprites(cache, tmp)
        hide = {(f["x"], f["y"]) for f in cache.get("HideFrames") or []}
        for module in template.get("ThemeList") or []:
            slot = module_slot(module, cache)
            if slot:
                slots.append(slot)

    manifest = {
        "version": 1,
        "id": theme_id,
        "name": theme_id,
        "fps": float(template.get("VideoFrameRate") or 25),
        "video": "video.h264",
        "video_mp4": "video.mp4",
        "preview": "preview.jpg",
        "hide_ranges": [list(p) for p in sorted(hide)],
        "labels": sorted(labels),
        "units": sorted(units),
        "slots": slots,
    }
    (tmp / "theme.json").write_text(json.dumps(manifest, indent=2) + "\n")

    final, old = dest_dir / theme_id, dest_dir / f"{theme_id}.old"
    shutil.rmtree(old, ignore_errors=True)
    if final.exists():
        final.rename(old)
    tmp.rename(final)
    shutil.rmtree(old, ignore_errors=True)
    return manifest


def default_dest():
    base = os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config")
    return Path(base) / "lianli" / "3d-themes"


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--source", required=True, help="hydroshift-ii-oled-curve directory")
    ap.add_argument("--dest", type=Path, default=default_dest(),
                    help="theme library to write to (default: %(default)s)")
    args = ap.parse_args(argv)
    template_dir = Path(args.source, "template")
    templates = sorted(template_dir.glob("3D*.template"))
    if not templates:
        print(f"no 3D*.template files under {template_dir}; "
              "--source must be L-Connect's hydroshift-ii-oled-curve folder", file=sys.stderr)
        return 1
    args.dest.mkdir(parents=True, exist_ok=True)
    imported = 0
    for template in templates:
        try:
            manifest = import_theme(template, args.source, args.dest)
        except Exception as e:
            print(f"{template.stem}: failed: {e}", file=sys.stderr)
            continue
        if manifest is None:
            print(f"{template.stem}: skipped (no video)")
            continue
        imported += 1
        print(f"{manifest['id']}: {len(manifest['slots'])} slots, "
              f"{len(manifest['labels'])} labels, {len(manifest['units'])} units")
    return 0 if imported else 1


if __name__ == "__main__":
    sys.exit(main())
