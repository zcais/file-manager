import sys, struct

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
raw = get_frame_raw(sys.argv[2], 32, 32)
print(f"disk-ico 32px frame {len(raw)}B head={raw[:12].hex()}")
hit = exe.find(raw)
print("FOUND in exe @", hit) if hit >= 0 else print("NOT in exe")
