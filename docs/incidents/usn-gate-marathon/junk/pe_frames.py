import struct
import sys
from io import BytesIO
from PIL import Image

RT_ICON = 10
RT_GROUP_ICON = 14

path = sys.argv[1]
data = open(path, "rb").read()

e_lfanew = struct.unpack_from("<I", data, 0x3C)[0]
coff = e_lfanew + 4
num_sections = struct.unpack_from("<H", data, coff + 2)[0]
opt_size = struct.unpack_from("<H", data, coff + 16)[0]
sec_table = coff + 20 + opt_size

rsrc_va = rsrc_raw = None
for i in range(num_sections):
    off = sec_table + i * 40
    name = data[off:off + 8].rstrip(b"\x00").decode()
    va, raw_size, raw_ptr = struct.unpack_from("<II I", data, off + 8)
    if name == ".rsrc":
        rsrc_va, rsrc_raw = va, raw_ptr
if rsrc_va is None:
    print("NO .rsrc")
    sys.exit(1)

def parse_dir(off, depth):
    n_named, n_id = struct.unpack_from("<HH", data, off + 12)
    entries = []
    for i in range(n_named + n_id):
        e_off = off + 16 + i * 8
        name_id, field_off = struct.unpack_from("<II", data, e_off)
        if field_off & 0x80000000:
            entries.append((name_id & 0xFFFF, parse_dir(rsrc_raw + (field_off & 0x7FFFFFFF), depth + 1)))
        else:
            data_rva, size = struct.unpack_from("<II", data, rsrc_raw + field_off)
            file_off = data_rva - rsrc_va + rsrc_raw
            entries.append((name_id & 0xFFFF, ("data", file_off, size)))
    return entries

root = parse_dir(rsrc_raw, 0)
frames = []
for type_id, sub in root:
    if type_id == RT_ICON:
        for name_id, leaf in sub:
            kind, file_off, size = leaf
            frames.append((name_id, data[file_off:file_off + size]))
    elif type_id == RT_GROUP_ICON:
        print("group icon entries:", [(n, l) for n, l in sub])

def metrics(png_bytes):
    im = Image.open(BytesIO(png_bytes)).convert("RGB")
    w, h = im.size
    edge = [im.getpixel((x, y)) for y in (1, h - 2) for x in range(2, w - 2)]
    edge_b = sum(sum(p) / 3 for p in edge) / len(edge)
    c = w // 4
    center = [im.getpixel((x, y)) for y in range(c, h - c) for x in range(c, w - c)]
    center_b = sum(sum(p) / 3 for p in center) / len(center)
    return w, edge_b, center_b

print("--- exe RT_ICON frames (PNG) ---")
for name_id, blob in frames:
    if blob[:4] == b"\x89PNG":
        w, eb, cb = metrics(blob)
        print("id=%d %dx%d edge=%.0f center=%.0f" % (name_id, w, w, eb, cb))
    else:
        print("id=%d non-PNG (%d bytes, bmp-ish)" % (name_id, len(blob)))
