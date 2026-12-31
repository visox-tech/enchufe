"""Dibuja el icono provisional: un enchufe claro sobre mosaico morado."""
from pathlib import Path
from PIL import Image, ImageDraw
N = 1024
im = Image.new("RGBA", (N, N)); d = ImageDraw.Draw(im)
d.rounded_rectangle((40, 40, N - 40, N - 40), 250, fill=(107, 63, 160, 255))
b = (243, 240, 250, 255)
for x in (372, 572): d.rounded_rectangle((x, 200, x + 80, 440), 40, fill=b)
d.rounded_rectangle((282, 390, 742, 480), 40, fill=b)
d.pieslice((302, 240, 722, 690), 0, 180, fill=b); d.rectangle((302, 440, 722, 466), fill=b)
d.rounded_rectangle((472, 640, 552, 840), 40, fill=b)
im.resize((256, 256), Image.LANCZOS).save(Path(__file__).parent.parent / "enchufe.ico", sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
