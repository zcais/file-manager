import sys, struct, io
from PIL import Image

def frames(path):
    data = open(path, "rb").read()
    _, ico_type, count = struct.unpack("<HHH", data[:6])
    out = []
    for i in range(count):
        o = 6 + i * 16
        w, h, _, _, planes, bpp, size, off = struct.unpack("<BBBBHHII", data[o:o+16])
        w = w or 256; h = h or 256
        raw = data[off:off+size]
        fmt = "PNG" if raw[:4] == b"\x89PNG" else "DIB"
        out.append((w, h, fmt, size, raw))
    return out

target = sys.argv[1]
for w, h, fmt, size, raw in frames(target):
    print(f"frame {w}x{h} fmt={fmt} bytes={size}")
    if (w, h) == (32, 32):
        img = Image.open(io.BytesIO(raw)).convert("RGB")
        px = [img.getpixel((x, y)) for x in range(14, 18) for y in range(14, 18)]
        lum = sum(0.2126*p[0] + 0.7152*p[1] + 0.0722*p[2] for p in px) / len(px)
        print(f"  32px center_lum={lum:.0f}/255")
        print(f"  32px_frame_md5_head={raw[:16].hex()}")
