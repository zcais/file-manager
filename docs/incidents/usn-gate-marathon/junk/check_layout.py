import sys
from PIL import Image

im = Image.open(sys.argv[1])
im32 = im.resize((32, 32))

def avg(box):
    px = [im32.getpixel((x, y)) for y in range(box[1], box[3]) for x in range(box[0], box[2])]
    return sum(p[0] + p[1] + p[2] for p in px) / (len(px) * 3)

tl = avg((2, 2, 6, 6)); br = avg((26, 26, 30, 30)); top = avg((8, 2, 24, 6)); center = avg((12, 12, 20, 20))
dark = sum(1 for y in range(32) for x in range(32) if sum(im32.getpixel((x, y))[:3]) / 3 < 100)
print("cornerTL=%.0f cornerBR=%.0f edgeTop=%.0f center=%.0f darkRatio=%.0f%%" % (tl, br, top, center, dark / 1024 * 100))
