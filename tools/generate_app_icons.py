#!/usr/bin/env python3
"""Reproducible 4-OS icon generator for Straight Send (#42)."""
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "app"

SVG_MASTER = """<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 108 108" width="1024" height="1024">
  <defs>
    <linearGradient id="bg" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#0D47A1"/>
      <stop offset="55%" stop-color="#1976D2"/>
      <stop offset="100%" stop-color="#00ACC1"/>
    </linearGradient>
  </defs>
  <rect x="4" y="4" width="100" height="100" rx="22" fill="url(#bg)"/>
  <polygon points="27,40 37,40 47,54 37,68 27,68 37,54" fill="#FFFFFF" fill-opacity="0.72"/>
  <polygon points="43,35 81,54 43,73 52,54" fill="#FFFFFF"/>
</svg>
"""

ANDROID_ADAPTIVE_XML = """<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@drawable/ic_launcher_background" />
    <foreground android:drawable="@drawable/ic_launcher_foreground" />
    <monochrome android:drawable="@drawable/ic_launcher_monochrome" />
</adaptive-icon>
"""

ANDROID_BG_XML = """<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    xmlns:aapt="http://schemas.android.com/aapt"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="108"
    android:viewportHeight="108">
    <path android:pathData="M0,0h108v108h-108z">
        <aapt:attr name="android:fillColor">
            <gradient
                android:startX="0"
                android:startY="0"
                android:endX="108"
                android:endY="108"
                android:type="linear">
                <item android:offset="0.0" android:color="#FF0D47A1" />
                <item android:offset="0.55" android:color="#FF1976D2" />
                <item android:offset="1.0" android:color="#FF00ACC1" />
            </gradient>
        </aapt:attr>
    </path>
</vector>
"""

ANDROID_FG_XML = """<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="108"
    android:viewportHeight="108">
    <path
        android:fillColor="#B8FFFFFF"
        android:pathData="M27,40 L37,40 L47,54 L37,68 L27,68 L37,54 Z" />
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M43,35 L81,54 L43,73 L52,54 Z" />
</vector>
"""

ANDROID_MONO_XML = """<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="108"
    android:viewportHeight="108">
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M27,40 L37,40 L47,54 L37,68 L27,68 L37,54 Z M43,35 L81,54 L43,73 L52,54 Z" />
</vector>
"""

ANDROID_STAT_NOTIF_XML = """<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="24dp"
    android:height="24dp"
    android:viewportWidth="24"
    android:viewportHeight="24">
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M2.5,6.8 L6.1,6.8 L9.6,12 L6.1,17.2 L2.5,17.2 L6.0,12 Z M8.5,5.0 L22.0,12 L8.5,19.0 L11.7,12 Z" />
</vector>
"""


def lerp(a: int, b: int, t: float) -> int:
    return int(round(a + (b - a) * t))


def gradient_color(t: float) -> tuple[int, int, int, int]:
    # #0D47A1 -> #1976D2 (0.55) -> #00ACC1 (1.0)
    c0 = (0x0D, 0x47, 0xA1)
    c1 = (0x19, 0x76, 0xD2)
    c2 = (0x00, 0xAC, 0xC1)
    if t <= 0.55:
        u = t / 0.55
        return (lerp(c0[0], c1[0], u), lerp(c0[1], c1[1], u), lerp(c0[2], c1[2], u), 255)
    u = (t - 0.55) / 0.45
    return (lerp(c1[0], c2[0], u), lerp(c1[1], c2[1], u), lerp(c1[2], c2[2], u), 255)


def render_icon(size: int, margin_frac: float = 0.04, radius_frac: float = 0.22) -> Image.Image:
    """Render an anti-aliased Straight Send icon using 4x supersampling."""
    ss = max(size * 4, 512)
    # Build diagonal gradient
    grad = Image.new("RGBA", (ss, ss))
    px = grad.load()
    denom = float(2 * (ss - 1))
    for y in range(ss):
        for x in range(ss):
            px[x, y] = gradient_color((x + y) / denom)

    # Rounded-square mask
    margin = int(round(ss * margin_frac))
    box = [margin, margin, ss - margin, ss - margin]
    radius = int(round((ss - 2 * margin) * radius_frac))

    mask = Image.new("L", (ss, ss), 0)
    ImageDraw.Draw(mask).rounded_rectangle(box, radius=radius, fill=255)

    canvas = Image.new("RGBA", (ss, ss), (0, 0, 0, 0))
    canvas.paste(grad, (0, 0), mask)

    # Map 108x108 vector coordinates onto the inner rounded-square canvas
    inner_w = ss - 2 * margin
    scale = inner_w / 100.0
    ox = margin - 4.0 * scale
    oy = margin - 4.0 * scale

    def pt(vx: float, vy: float) -> tuple[float, float]:
        return (ox + vx * scale, oy + vy * scale)

    overlay = Image.new("RGBA", (ss, ss), (0, 0, 0, 0))
    draw = ImageDraw.Draw(overlay)

    # Rear speed chevron (72% white)
    rear = [pt(27, 40), pt(37, 40), pt(47, 54), pt(37, 68), pt(27, 68), pt(37, 54)]
    draw.polygon(rear, fill=(255, 255, 255, 184))

    # Front forward-send arrow (100% white)
    front = [pt(43, 35), pt(81, 54), pt(43, 73), pt(52, 54)]
    draw.polygon(front, fill=(255, 255, 255, 255))

    composed = Image.alpha_composite(canvas, overlay)
    return composed.resize((size, size), Image.Resampling.LANCZOS)


def main() -> None:
    # 1. Brand masters
    (APP / "assets/brand/straightsend_icon.svg").write_text(SVG_MASTER, encoding="utf-8")
    master_1024 = render_icon(1024, margin_frac=0.04, radius_frac=0.22)
    master_1024.save(APP / "assets/brand/straightsend_icon_1024.png")

    # 2. Android legacy mipmaps + adaptive/monochrome/status-bar vectors
    android_res = APP / "android/app/src/main/res"
    for folder, px in [
        ("mipmap-mdpi", 48),
        ("mipmap-hdpi", 72),
        ("mipmap-xhdpi", 96),
        ("mipmap-xxhdpi", 144),
        ("mipmap-xxxhdpi", 192),
    ]:
        out = android_res / folder / "ic_launcher.png"
        out.parent.mkdir(parents=True, exist_ok=True)
        master_1024.resize((px, px), Image.Resampling.LANCZOS).save(out)

    (android_res / "mipmap-anydpi-v26/ic_launcher.xml").write_text(
        ANDROID_ADAPTIVE_XML, encoding="utf-8"
    )
    (android_res / "drawable/ic_launcher_background.xml").write_text(
        ANDROID_BG_XML, encoding="utf-8"
    )
    (android_res / "drawable/ic_launcher_foreground.xml").write_text(
        ANDROID_FG_XML, encoding="utf-8"
    )
    (android_res / "drawable/ic_launcher_monochrome.xml").write_text(
        ANDROID_MONO_XML, encoding="utf-8"
    )
    (android_res / "drawable/ic_stat_straightsend.xml").write_text(
        ANDROID_STAT_NOTIF_XML, encoding="utf-8"
    )

    # 3. macOS AppIcon.appiconset (Apple HIG ~9% outer margin)
    macos_master = render_icon(1024, margin_frac=0.09, radius_frac=0.225)
    macos_dir = APP / "macos/Runner/Assets.xcassets/AppIcon.appiconset"
    for px in [16, 32, 64, 128, 256, 512, 1024]:
        macos_master.resize((px, px), Image.Resampling.LANCZOS).save(
            macos_dir / f"app_icon_{px}.png"
        )

    # 4. Windows multi-resolution .ico
    win_ico = APP / "windows/runner/resources/app_icon.ico"
    master_1024.save(
        win_ico,
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

    # 5. Linux desktop icon (PNG + SVG)
    linux_res = APP / "linux/runner/resources"
    linux_res.mkdir(parents=True, exist_ok=True)
    (linux_res / "in.premansh.straightsend.svg").write_text(SVG_MASTER, encoding="utf-8")
    master_1024.resize((512, 512), Image.Resampling.LANCZOS).save(
        linux_res / "in.premansh.straightsend.png"
    )
    print("Generated Straight Send icons for Android, macOS, Windows, and Linux.")


if __name__ == "__main__":
    main()
