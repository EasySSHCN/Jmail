# m1w20-anim-build.py - assemble animated WebP (light/dark) from captured frames
# W20 v196: window is captured at exactly 1161x778 -> frames are final size, no resize.
from PIL import Image
import os

LIMIT = 1500 * 1024
DURATION = 900  # ms per frame

def build(theme):
    frames_dir = rf"C:\jmail-demo\frames\{theme}"
    names = sorted(f for f in os.listdir(frames_dir) if f.endswith(".png"))
    imgs = []
    for n in names:
        im = Image.open(os.path.join(frames_dir, n)).convert("RGB")
        if im.size != (1161, 778):
            raise SystemExit(f"frame size mismatch: {n} is {im.size}, want (1161, 778)")
        imgs.append(im)
    out = rf"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\website\assets\app-{theme}.webp"
    q = 80
    while q >= 45:
        imgs[0].save(out, "WEBP", save_all=True, append_images=imgs[1:], duration=DURATION,
                     loop=0, quality=q, method=6)
        size = os.path.getsize(out)
        print(f"{theme}: q={q} size={size}B frames={len(imgs)}")
        if size <= LIMIT:
            break
        q -= 5
    return size <= LIMIT, q, size

ok1, q1, s1 = build("light")
ok2, q2, s2 = build("dark")
print("ANIM_OK" if ok1 and ok2 else "ANIM_SIZE_FAIL", f"light_q{q1}={s1}B dark_q{q2}={s2}B")
