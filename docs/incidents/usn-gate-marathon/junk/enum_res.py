import sys, ctypes
from ctypes import wintypes
from PIL import Image
import io, os

k32 = ctypes.windll.kernel32
LOAD_LIBRARY_AS_DATAFILE = 0x2
RT_GROUP_ICON = 14
RT_ICON = 3
ENUMRESTYPEPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HANDLE, ctypes.wintypes.LPVOID, ctypes.wintypes.LPVOID, ctypes.c_ssize_t)

def lum_of_ico_bytes(data):
    try:
        img = Image.open(io.BytesIO(data)).convert("RGB")
    except Exception as e:
        return ("PNG?", None, str(e))
    w, h = img.size
    px = [img.getpixel((x, y)) for x in range(w//2-2, w//2+2) for y in range(h//2-2, h//2+2)]
    lum = sum(0.2126*p[0]+0.7152*p[1]+0.0722*p[2] for p in px)/len(px)
    return (f"{w}x{h}", round(lum), "png-ok")

def dib_to_pil(data, width, height):
    # ICON DIB: BITMAPINFOHEADER(height=2*real) + pixels(BGRA bottom-up) + AND mask
    import struct
    hdr = struct.unpack("<IiiHHIIiiII", data[:40])
    bpp = hdr[5]
    real_h = hdr[3] // 2
    pixel_data = data[40:40 + width*real_h*4]
    img = Image.new("RGB", (width, real_h))
    for y in range(real_h):
        row = data[40 + (real_h-1-y)*width*4 : 40 + (real_h-y)*width*4]
        for x in range(width):
            b, g, r, a = row[x*4:x*4+4]
            img.putpixel((x, y), (r, g, b))
    return img

def main(exe):
    h = k32.LoadLibraryExW(exe, None, LOAD_LIBRARY_AS_DATAFILE)
    if not h:
        print("LOAD_FAIL", ctypes.GetLastError()); return
    groups = []
    def cb(hmod, rtype, name, lp):
        if ctypes.cast(name, ctypes.POINTER(ctypes.c_wchar)).contents.value if (ctypes.cast(name, ctypes.c_void_p).value or 0) > 0xFFFF else None:
            pass
        v = ctypes.cast(name, ctypes.c_void_p).value
        if v is None:
            groups.append(None)
        elif v <= 0xFFFF:
            groups.append(v)
        else:
            groups.append(ctypes.wstring_at(v))
        return True
    cb2 = ENUMRESTYPEPROC(cb)
    k32.EnumResourceNamesW(h, RT_GROUP_ICON, cb2, 0)
    print("GROUP_ICON names:", groups)
    for gname in groups:
        res = k32.FindResourceW(h, ctypes.c_void_p(gname) if isinstance(gname, int) and gname <= 0xFFFF else gname, ctypes.c_void_p(RT_GROUP_ICON))
        if not res:
            print("find group fail", gname); continue
        sz = k32.SizeofResource(h, res)
        hg = k32.LoadResource(h, res)
        pg = k32.LockResource(hg)
        buf = ctypes.string_at(pg, sz)
        count = buf[4] | (buf[5] << 8)
        print(f"group={gname} entries={count}")
        for i in range(count):
            o = 6 + i*14
            w_, h_ = buf[o], buf[o+1]
            esz = int.from_bytes(buf[o+8:o+12], "little")
            eid = buf[o+12] | (buf[o+13] << 8)
            r2 = k32.FindResourceW(h, ctypes.c_void_p(eid), ctypes.c_void_p(RT_ICON))
            if not r2:
                print(f"  entry {w_}x{h_} id={eid} FIND_FAIL"); continue
            sz2 = k32.SizeofResource(h, r2)
            hr = k32.LoadResource(h, r2)
            pr = k32.LockResource(hr)
            data = ctypes.string_at(pr, sz2)
            if data[:4] == b"\x89PNG":
                name, lum, note = lum_of_ico_bytes(data)
                print(f"  entry {w_}x{h_} id={eid} size={sz2} PNG center_lum={lum} {note}")
            else:
                try:
                    img = dib_to_pil(data, w_ or 256, h_ or 256)
                    px = [img.getpixel((x, y)) for x in range(img.width//2-2, img.width//2+2) for y in range(img.height//2-2, img.height//2+2)]
                    lum = sum(0.2126*p[0]+0.7152*p[1]+0.0722*p[2] for p in px)/len(px)
                    print(f"  entry {w_}x{h_} id={eid} size={sz2} DIB center_lum={round(lum)}")
                except Exception as e:
                    print(f"  entry {w_}x{h_} id={eid} size={sz2} DIB decode fail: {e}")

main(sys.argv[1])
