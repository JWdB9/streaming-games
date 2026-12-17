# Draws the "SG" app icon in the LG1050_JW font with the game's palette.
# Run: python assets/make_icon.py  -> assets/icon.png (256 px) and assets/icon.ico
from PIL import Image, ImageDraw, ImageFont
import os
HERE = os.path.dirname(os.path.abspath(__file__))
FONT = r"D:\Claude\LG1050_JW\LG1050_JW.ttf"
PLUM, RED, PINK, WHITE = (0x40, 0x11, 0x34), (0xD6, 0x0B, 0x52), (0xEA, 0x4C, 0x8C), (255, 255, 255)

S = 1024  # draw large, scale down for smooth edges
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
r = S * 0.22
d.rounded_rectangle([0, 0, S - 1, S - 1], radius=r, fill=PLUM)
d.rounded_rectangle([S * 0.03, S * 0.03, S * 0.97, S * 0.97], radius=r * 0.86, outline=RED, width=int(S * 0.035))

def fit(text, max_w, max_h):
    size = 900
    while size > 10:
        f = ImageFont.truetype(FONT, size)
        x0, y0, x1, y1 = d.textbbox((0, 0), text, font=f)
        if x1 - x0 <= max_w and y1 - y0 <= max_h:
            return f, (x0, y0, x1, y1)
        size -= 10
    raise SystemExit("font did not fit")

font, (x0, y0, x1, y1) = fit("SG", S * 0.72, S * 0.62)
# "S" white, "G" pink, centred together.
aw = d.textlength("S", font=font)
ox = (S - (x1 - x0)) / 2 - x0
oy = (S - (y1 - y0)) / 2 - y0
d.text((ox, oy), "S", font=font, fill=WHITE)
d.text((ox + aw, oy), "G", font=font, fill=PINK)

big = img.resize((256, 256), Image.LANCZOS)
big.save(os.path.join(HERE, "icon.png"))
open(os.path.join(HERE, "icon.rgba"), "wb").write(big.convert("RGBA").tobytes())  # window icon
big.save(os.path.join(HERE, "icon.ico"), sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("ok")
