#!/usr/bin/env python3
"""Generate Daybreak app icons (PNG/ICO/ICNS) from the brand mark:
a rounded indigo tile with a rising sun over a horizon line."""
from PIL import Image, ImageDraw
import pathlib

OUT = pathlib.Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
OUT.mkdir(parents=True, exist_ok=True)

ACCENT = (79, 109, 245, 255)      # #4f6df5
ACCENT_DARK = (57, 80, 190, 255)
SUN = (242, 241, 238, 255)        # #f2f1ee
RAY = (247, 201, 107, 255)        # #f7c96b
HORIZON = (43, 51, 80, 255)       # #2b3350


def draw_icon(size: int) -> Image.Image:
    s = 4  # supersample
    n = size * s
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # Tile with vertical gradient
    radius = int(n * 0.225)
    grad = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    gd = ImageDraw.Draw(grad)
    for y in range(n):
        t = y / n
        c = tuple(int(a + (b - a) * t) for a, b in zip(ACCENT, ACCENT_DARK))
        gd.line([(0, y), (n, y)], fill=c)
    mask = Image.new("L", (n, n), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, n - 1, n - 1], radius=radius, fill=255)
    img.paste(grad, (0, 0), mask)
    # Sun halo (rays arc) above horizon
    cx, cy = n / 2, n * 0.56
    halo_r = n * 0.30
    d.pieslice([cx - halo_r, cy - halo_r, cx + halo_r, cy + halo_r], 180, 360, fill=RAY)
    # Sun disc
    sun_r = n * 0.21
    d.ellipse([cx - sun_r, cy - sun_r, cx + sun_r, cy + sun_r], fill=SUN)
    # Horizon bar
    bar_h = n * 0.045
    d.rounded_rectangle(
        [n * 0.14, cy - bar_h / 2, n * 0.86, cy + bar_h / 2],
        radius=bar_h / 2, fill=HORIZON,
    )
    return img.resize((size, size), Image.LANCZOS)


base = draw_icon(1024)
base.save(OUT / "icon.png")
for size, name in [(32, "32x32.png"), (128, "128x128.png"), (256, "128x128@2x.png")]:
    draw_icon(size).save(OUT / name)
# Windows ICO with embedded sizes
draw_icon(256).save(OUT / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
# macOS ICNS
base.save(OUT / "icon.icns")
# Square logos for potential Windows store targets
for size in (30, 44, 71, 89, 107, 142, 150, 284, 310):
    draw_icon(size).save(OUT / f"Square{size}x{size}Logo.png")
draw_icon(50).save(OUT / "StoreLogo.png")
print("icons written to", OUT)
