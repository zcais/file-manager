import sys
from PIL import Image

ico = Image.open(sys.argv[1])
for s in (16, 24, 32):
    im = ico.resize((s, s))
    edge = [im.getpixel((x, y)) for y in (1, s - 2) for x in range(2, s - 2)]
    edge_b = sum(sum(p[:3]) / 3 for p in edge) / len(edge)
    center = [im.getpixel((x, y)) for y in range(s // 4, s - s // 4) for x in range(s // 4, s - s // 4)]
    center_b = sum(sum(p[:3]) / 3 for p in center) / len(center)
    print("%dpx: edge=%.0f center=%.0f contrast=%.0f" % (s, edge_b, center_b, center_b - edge_b))
