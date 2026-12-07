# -*- coding: utf-8 -*-
"""M1-W13 图标落位校验：像素尺寸 + PNG 格式 + 板式像素判定"""
import os
from PIL import Image

J = r'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail'
PLAN = [
    ('android/app/src/main/res/mipmap-mdpi/ic_launcher.png', 48, 'red'),
    ('android/app/src/main/res/mipmap-hdpi/ic_launcher.png', 72, 'red'),
    ('android/app/src/main/res/mipmap-xhdpi/ic_launcher.png', 96, 'red'),
    ('android/app/src/main/res/mipmap-xxhdpi/ic_launcher.png', 144, 'red'),
    ('android/app/src/main/res/mipmap-xxxhdpi/ic_launcher.png', 192, 'red'),
    ('android/app/src/main/res/mipmap-mdpi/ic_launcher_round.png', 48, 'red'),
    ('android/app/src/main/res/mipmap-hdpi/ic_launcher_round.png', 72, 'red'),
    ('android/app/src/main/res/mipmap-xhdpi/ic_launcher_round.png', 96, 'red'),
    ('android/app/src/main/res/mipmap-xxhdpi/ic_launcher_round.png', 144, 'red'),
    ('android/app/src/main/res/mipmap-xxxhdpi/ic_launcher_round.png', 192, 'red'),
    ('harmony/AppScope/resources/base/media/app_icon.png', 216, 'red'),
    ('harmony/entry/src/main/resources/base/media/icon.png', 96, 'red'),
    ('website/favicon-16.png', 16, 'white'),
    ('website/favicon-32.png', 32, 'white'),
    ('website/favicon-48.png', 48, 'white'),
    ('website/apple-touch-icon.png', 180, 'white'),
]

def plate_ratio(im):
    """红板判定（W9 同口径 R>150 且 R>G*1.7 且 R>B*1.7）+ 白像素占比"""
    im = im.convert('RGBA')
    px = list(im.getdata())
    total = len(px)
    red = sum(1 for r, g, b, a in px if a > 0 and r > 150 and r > g * 1.7 and r > b * 1.7)
    white = sum(1 for r, g, b, a in px if a > 0 and r > 220 and g > 220 and b > 220)
    return red / total * 100, white / total * 100

ok = True
for p, size, expect in PLAN:
    fp = os.path.join(J, p)
    im = Image.open(fp)
    good = im.width == size and im.height == size and im.format == 'PNG'
    red_pct, white_pct = plate_ratio(im)
    plate_ok = red_pct > white_pct if expect == 'red' else white_pct > red_pct
    ok = ok and good and plate_ok
    print(f"{'PASS' if good and plate_ok else 'FAIL'}  {p}: {im.width}x{im.height} {im.format}  red={red_pct:.1f}% white={white_pct:.1f}%")
print('ALL PASS' if ok else 'SOME FAIL')
