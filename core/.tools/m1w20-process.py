# m1w20 asset processing: 2113x1416 -> 1161x778 (exact container ratio) + WebP/PNG
from PIL import Image
import os, sys

SRC_LIGHT = r"C:\jmail-demo\shot-light.png"
SRC_DARK  = r"C:\jmail-demo\shot-dark.png"
OUT_DIR   = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\website\assets"
TARGET    = (1161, 778)
LIMIT     = 200 * 1024

def process(src, stem):
    img = Image.open(src).convert("RGB")
    w, h = img.size
    ratio_img = w / h
    ratio_target = 1161 / 778
    assert abs(ratio_img - ratio_target) < 0.01, f"ratio mismatch: {ratio_img:.5f} vs {ratio_target:.5f}"
    resized = img.resize(TARGET, Image.LANCZOS)

    # PNG fallback
    png_path = os.path.join(OUT_DIR, f"app-{stem}.png")
    resized.save(png_path, "PNG", optimize=True)

    # WebP: start q82, walk down until <=200KB (floor q55)
    webp_path = os.path.join(OUT_DIR, f"app-{stem}.webp")
    q = 82
    while q >= 55:
        resized.save(webp_path, "WEBP", quality=q, method=6)
        size = os.path.getsize(webp_path)
        if size <= LIMIT:
            break
        q -= 4
    size_png = os.path.getsize(png_path)
    size_webp = os.path.getsize(webp_path)
    print(f"{stem}: png={size_png}B webp={size_webp}B q={q} ok_png={size_png<=500*1024} ok_webp={size_webp<=LIMIT}")
    return size_webp <= LIMIT

ok1 = process(SRC_LIGHT, "light")
ok2 = process(SRC_DARK, "dark")
print("ALL_OK" if ok1 and ok2 else "SIZE_FAIL")
