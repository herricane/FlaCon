"""Generate the Android launcher icons from crates/gui/app-icon.png.

Usage (from crates/gui/android):
    uv run --with pillow python make_icons.py

The adaptive icon is a full-bleed 108dp background image: the desktop art's
rounded square is extended to the edges by repeating its border pixels, and
the ring is scaled to sit inside the 66dp safe zone. The foreground layer is
transparent, because the art is a single piece.
"""
from pathlib import Path
from PIL import Image

HERE = Path(__file__).resolve().parent
SRC = HERE.parent / "app-icon.png"
RES = HERE / "app" / "src" / "main" / "res"

DENSITIES = {
    "mdpi": 1.0,
    "hdpi": 1.5,
    "xhdpi": 2.0,
    "xxhdpi": 3.0,
    "xxxhdpi": 4.0,
}

# The opaque rounded square inside app-icon.png (1024x1024), measured.
SQUARE = (100, 100, 924, 924)
# Ring diameter as a fraction of the square's width (measured: 573 / 824).
RING_FRACTION = 573 / 824
# Android's safe zone: 66dp of the 108dp adaptive canvas.
RING_TARGET_DP = 60.0


def square_art(src: Image.Image) -> Image.Image:
    """Crop the rounded square out of the source icon."""
    return src.crop(SQUARE)


def full_bleed(square: Image.Image, size: int) -> Image.Image:
    """Scale the square art into the 108dp canvas, filling the outside seamlessly.

    The square has a vertical gradient only, so each row outside the rounded
    corners is filled with that row's edge colour and the art is pasted on top.
    """
    # Canvas is 108dp; scale the square so the ring lands at RING_TARGET_DP.
    scale = (RING_TARGET_DP / RING_FRACTION) / 108.0
    art_size = max(1, round(size * scale))
    art = square.resize((art_size, art_size), Image.LANCZOS)
    offset = (size - art_size) // 2
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 255))
    px = art.load()
    out = canvas.load()
    probe_x = art_size // 16  # inside the square, clear of the rounded corner
    for y in range(size):
        sy = y - offset
        sy_clamped = min(max(sy, 0), art_size - 1)
        colour = px[probe_x, sy_clamped]
        for x in range(size):
            sx = x - offset
            if 0 <= sx < art_size and 0 <= sy < art_size:
                pixel = px[sx, sy]
                # Opaque art only: the source's drop shadow and rounded-corner
                # cut-outs fall back to the row colour, so there is no halo.
                if pixel[3] >= 250:
                    out[x, y] = pixel
                    continue
            out[x, y] = colour
    return canvas


def circular(square: Image.Image, size: int) -> Image.Image:
    """Mask the square art to a circle for the legacy round icon."""
    from PIL import ImageDraw

    art = square.resize((size, size), Image.LANCZOS)
    mask = Image.new("L", (size * 4, size * 4), 0)
    ImageDraw.Draw(mask).ellipse((0, 0, size * 4 - 1, size * 4 - 1), fill=255)
    mask = mask.resize((size, size), Image.LANCZOS)
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    out.paste(art, (0, 0), mask)
    return out


def splash(square: Image.Image, size: tuple[int, int]) -> Image.Image:
    """Dark launch screen with the icon centred, matching the app's look."""
    w, h = size
    top, bottom = (24, 36, 58), (10, 17, 29)
    bg = Image.new("RGB", (w, h))
    px = bg.load()
    for y in range(h):
        t = y / max(1, h - 1)
        colour = tuple(round(a + (b - a) * t) for a, b in zip(top, bottom))
        for x in range(w):
            px[x, y] = colour
    icon_px = round(min(w, h) * 0.30)
    art = circular(square, icon_px)
    bg.paste(art, ((w - icon_px) // 2, (h - icon_px) // 2), art)
    return bg


def main() -> None:
    src = Image.open(SRC).convert("RGBA")
    square = square_art(src)
    for name, scale in DENSITIES.items():
        d = RES / f"mipmap-{name}"
        d.mkdir(parents=True, exist_ok=True)
        adaptive_px = round(108 * scale)
        full_bleed(square, adaptive_px).save(d / "ic_launcher_background.png")
        Image.new("RGBA", (adaptive_px, adaptive_px), (0, 0, 0, 0)).save(
            d / "ic_launcher_foreground.png"
        )
        legacy_px = round(48 * scale)
        src.resize((legacy_px, legacy_px), Image.LANCZOS).save(d / "ic_launcher.png")
        circular(square, legacy_px).save(d / "ic_launcher_round.png")
        print(f"mipmap-{name}: adaptive {adaptive_px}px, legacy {legacy_px}px")

    for path in sorted(RES.glob("drawable*/splash.png")):
        with Image.open(path) as old:
            size = old.size
        splash(square, size).save(path)
        print(f"{path.relative_to(RES)}: splash {size[0]}x{size[1]}")


if __name__ == "__main__":
    main()
