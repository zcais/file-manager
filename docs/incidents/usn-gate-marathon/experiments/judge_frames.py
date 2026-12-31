import io
from PIL import Image

for i in range(1, 8):
    d = open(f"ai-images/pe-rt3-{i}.bin", "rb").read()
    img = Image.open(io.BytesIO(d)).convert("RGB")
    w, h = img.size
    px = [img.getpixel((x, y)) for x in range(w // 2 - 2, w // 2 + 2) for y in range(h // 2 - 2, h // 2 + 2)]
    lum = sum(0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2] for p in px) / len(px)
    print(f"frame{i} {w}x{h} center_lum={lum:.0f}/255")
