"""Puts the pictures of test/screens_test.dart on contact sheets, one for every state: deck, phone, phone on its side and desktop,
each in English and Arabic. Needs Pillow. Names choose some of them, --large or --calm the pictures of that run."""
import sys
from pathlib import Path
from PIL import Image

root = Path(__file__).resolve().parent.parent / "build" / "screens"
gap, ground = 24, (40, 42, 48)
wanted = [a for a in sys.argv[1:] if not a.startswith("--")]
folder = next((a[2:] for a in sys.argv[1:] if a.startswith("--")), "all")
out_folder = root / ("sheets" if folder == "all" else f"sheets_{folder}")


def sheet(scene):
    def load(shape, width):
        out = []
        for language in ("en", "ar"):
            f = root / folder / f"{scene}_{shape}_{language}.png"
            if not f.exists():
                return None
            i = Image.open(f).convert("RGB")
            out.append(i.resize((width, round(i.height * width / i.width)), Image.LANCZOS) if width != i.width else i)
        return out

    deck, phone, side, desk = load("deck", 800), load("phone", 412), load("side", 760), load("desk", 800)
    rows = [r for r in (deck, desk) if r]
    wide = 2 * 800 + gap
    middle = None
    if phone and side:
        middle = Image.new("RGB", (412 * 2 + 760 + gap * 2, 915), ground)
        for i, p in enumerate(phone):
            middle.paste(p, (i * (412 + gap), 0))
        for i, p in enumerate(side):
            middle.paste(p, (2 * (412 + gap), i * (p.height + gap)))
    parts = []
    for r in rows:
        line = Image.new("RGB", (wide, r[0].height), ground)
        line.paste(r[0], (0, 0))
        line.paste(r[1], (800 + gap, 0))
        parts.append(line)
    if middle:
        parts.insert(1, middle)
    if not parts:
        return
    all_ = Image.new("RGB", (max(p.width for p in parts) + 2 * gap, sum(p.height + gap for p in parts) + gap), ground)
    y = gap
    for p in parts:
        all_.paste(p, (gap, y))
        y += p.height + gap
    out_folder.mkdir(parents=True, exist_ok=True)
    all_.save(out_folder / f"{scene}.png")
    print(scene, all_.size)


scenes = sorted({f.stem.rsplit("_", 2)[0] for f in (root / folder).glob("*.png")})
for s in scenes:
    if not wanted or any(s.startswith(w) for w in wanted):
        sheet(s)
