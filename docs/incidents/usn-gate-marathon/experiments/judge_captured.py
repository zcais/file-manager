import sys
from PIL import Image

im = Image.open(sys.argv[1]).convert("RGB")
w, h = im.size
edge = [im.getpixel((x, y)) for y in (1, h - 2) for x in range(2, w - 2)]
edge_b = sum(sum(p) / 3 for p in edge) / len(edge)
c = w // 4
center = [im.getpixel((x, y)) for y in range(c, h - c) for x in range(c, w - c)]
center_b = sum(sum(p) / 3 for p in center) / len(center)
print("captured %dx%d edge=%.0f center=%.0f" % (w, h, edge_b, center_b))
if edge_b < 120 and center_b > 180:
    print("VERDICT: D-draft (ink base + linen paper) RUNNING - taskbar shows NEW logo")
elif center_b < 120:
    print("VERDICT: round-2 dark-paper variant - taskbar shows OLD")
else:
    print("VERDICT: unknown/round-1 light")
