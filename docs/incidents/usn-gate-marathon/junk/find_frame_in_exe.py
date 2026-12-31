import sys, struct
from PIL import Image

def get_frame_raw(path, tw, th):
    data = open(path, "rb").read()
    _, _, count = struct.unpack("<HHH", data[:6])
    for i in range(count):
        o = 6 + i * 16
        w, h, _, _, _, _, size, off = struct.unpack("<BBBBHHII", data[o:o+16])
        w = w or 256; h = h or 256
        if (w, h) == (tw, th):
            return data[off:off+size]
    return None

exe = open(sys.argv[1], "rb").read()
ico_dark, ico_old = sys.argv[2], sys.argv[3]
for label, path in (("dark", ico_dark), ("old", ico_old)):
    raw = get_frame_raw(path, 32, 32)
    if raw is None:
        print(label, "no 32px frame"); continue
    hit = exe.find(raw)
    print(f"{label} 32px frame ({len(raw)}B, head={raw[:8].hex()}): {'FOUND in exe @' + str(hit) if hit >= 0 else 'NOT in exe'}")
