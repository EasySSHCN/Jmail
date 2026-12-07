#!/usr/bin/env python3
# build-icons-final.py - replace icons dir with smooth plate + build multi-size icon.ico + verify
from PIL import Image
import shutil, struct, os, glob

ICONS = r'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src-tauri\icons'
SRC = r'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src\src\assets\logo-plate-light.png'  # 64x64 smooth

# 1) rebuild icon.ico: use PIL multi-size save from the 256px master
master = Image.open(r'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src-tauri\icons\rebuild-256.png')
master = master.convert('RGBA')
ico_sizes = [(16,16),(24,24),(32,32),(48,48),(64,64),(128,128),(256,256)]
master.save(os.path.join(ICONS, 'icon.ico'), format='ICO', sizes=ico_sizes)
print('icon.ico rebuilt (multi-size)')

# 2) replace standard pngs from rebuild assets (already smooth)
repl = {
    '32x32.png': 'rebuild-32.png',
    '64x64.png': 'rebuild-64.png',
    '128x128.png': 'rebuild-128.png',
    '128x128@2x.png': 'rebuild-256.png',
    'icon.png': 'rebuild-512.png',
}
for dst, src in repl.items():
    src_p = os.path.join(ICONS, src)
    if os.path.exists(src_p):
        shutil.copy2(src_p, os.path.join(ICONS, dst))
        print(f'  {dst} <- {src}')
    else:
        print(f'  SKIP {dst} (source missing: {src})')

# Square Logo variants
for sz in [30, 44, 71, 89, 107, 142, 150, 284, 310]:
    m = Image.open(r'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src-tauri\icons\rebuild-256.png').convert('RGBA')
    m = m.resize((sz, sz), Image.LANCZOS)
    m.save(os.path.join(ICONS, f'Square{sz}x{sz}Logo.png'))
    print(f'  Square{sz}x{sz}Logo.png saved')
print('Square Logo variants done')
