"""Draws assets/logo/rusted-bg.icns from the shapes of rusted-bg.svg. Needs Pillow.

    python packaging/macos/icon.py
"""
import pathlib
from PIL import Image, ImageDraw

SIDE, OVER = 1024, 4
size = SIDE * OVER
image = Image.new("RGBA", (size, size))
draw = ImageDraw.Draw(image)
# Apple's grid: a plate of 824 in a canvas of 1024.
draw.rounded_rectangle([100 * OVER, 100 * OVER, 924 * OVER, 924 * OVER], 185 * OVER, fill="#202127")
scale = 600 * OVER / 64
at = lambda points: [(size / 2 + (x - 32) * scale, size / 2 + (y - 32) * scale) for x, y in points]
draw.polygon(at([(32, 2), (58, 17), (58, 47), (32, 62), (6, 47), (6, 17)]), fill="#FA7842")
draw.polygon(at([(32, 32), (58, 17), (58, 47), (32, 62)]), fill="#C9522A")
draw.polygon(at([(20, 16), (38, 16), (46, 23), (46, 31), (40, 36), (47, 47), (37.5, 47), (31.5, 37), (28, 37), (28, 47), (20, 47)]), fill="#101115")
hole = at([(28, 23.5), (28, 30.5), (36.5, 30.5), (38.5, 28.7), (38.5, 25.2), (36.5, 23.5)])
# The hole shows the two oranges behind the letter.
mask = Image.new("L", image.size)
ImageDraw.Draw(mask).polygon(hole, fill=255)
behind = Image.new("RGBA", image.size, "#FA7842")
ImageDraw.Draw(behind).polygon(at([(32, 32), (58, 17), (58, 47), (32, 62)]), fill="#C9522A")
image.paste(behind, mask=mask)
image = image.resize((SIDE, SIDE), Image.LANCZOS)
image.save(pathlib.Path(__file__).parents[2] / "assets/logo/rusted-bg.icns")
