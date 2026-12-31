import glob
import sys
from io import BytesIO
from PIL import Image

for f in sorted(glob.glob(sys.argv[1] + r"\pe-rt3-*.bin")):
    im = Image.open(BytesIO(open(f, "rb").read())).convert("RGB")
    w, h = im.size
    edge = [im.getpixel((x, y)) for y in (1, h - 2) for x in range(2, w - 2)]
    edge_b = sum(sum(p) / 3 for p in edge) / len(edge)
    c = w // 4
    center = [im.getpixel((x, y)) for y in range(c, h - c) for x in range(c, w - c)]
    center_b = sum(sum(p) / 3 for p in center) / len(center)
    verdict = "DARK(ink base)" if edge_b < 120 else "LIGHT(old)"
    print("%s %dx%d edge=%.0f center=%.0f -> %s" % (f.split("\\")[-1], w, h, edge_b, center_b, verdict))
