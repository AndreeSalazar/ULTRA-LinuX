#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Render original static graphite geometry; no assets or runtime animation."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter
import math
dest=Path(__file__).resolve().parents[1]/'src/rootfs/desktop/wallpaper-grafito.png'
w,h=1920,1080
im=Image.new('RGB',(480,270)); px=im.load()
for y in range(270):
    for x in range(480):
        cyan=math.exp(-((x-390)**2/105**2+(y-48)**2/88**2))*10
        violet=math.exp(-((x-135)**2/132**2+(y-201)**2/80**2))*8
        base=10+5*(1-y/270)
        px[x,y]=(round(base+violet*.6),round(base+cyan*.65),round(base+cyan*.9+violet))
im=im.resize((w,h),Image.Resampling.BICUBIC)
layer=Image.new('RGBA',(w,h));d=ImageDraw.Draw(layer)
# Layered matte graphite folds, thin edge highlight and restrained color.
d.polygon([(1110,0),(1920,0),(1920,690),(1380,960),(765,420)],fill=(26,28,33,200))
d.polygon([(1360,0),(1920,0),(1920,465),(1560,710),(1050,220)],fill=(38,40,46,175))
d.line([(1050,220),(1560,710),(1920,465)],fill=(75,84,95,95),width=2)
d.polygon([(0,815),(535,365),(1200,1080),(0,1080)],fill=(20,22,27,210))
d.line([(0,815),(535,365),(1200,1080)],fill=(70,82,95,95),width=2)
d.line([(1110,0),(765,420),(1380,960)],fill=(90,216,255,65),width=2)
d.line([(535,365),(796,646)],fill=(192,59,255,55),width=2)
Image.alpha_composite(im.convert('RGBA'),layer).convert('RGB').save(dest,optimize=True)
print(dest)
