import sys, ctypes, struct, io
from ctypes import wintypes
from PIL import Image

k32 = ctypes.windll.kernel32
LOAD_LIBRARY_AS_DATAFILE = 0x2
ENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HANDLE, ctypes.wintypes.LPVOID, ctypes.wintypes.LPVOID, ctypes.c_ssize_t)
RT_NAMES = {1: "CURSOR", 2: "BITMAP", 3: "ICON", 4: "MENU", 5: "DIALOG", 6: "STRING", 7: "FONTDIR", 8: "FONT", 9: "ACCELERATOR", 10: "RCDATA", 11: "MESSAGETABLE", 12: "GROUP_CURSOR", 14: "GROUP_ICON", 16: "VERSION", 24: "MANIFEST"}

def type_name(t):
    v = ctypes.cast(t, ctypes.c_void_p).value
    if v is None: return "NONE"
    if v <= 0xFFFF: return f"{RT_NAMES.get(v, str(v))}({v})"
    return ctypes.wstring_at(v)

def name_str(n):
    v = ctypes.cast(n, ctypes.c_void_p).value
    if v is None: return "NONE"
    if v <= 0xFFFF: return str(v)
    return ctypes.wstring_at(v)

def main(exe):
    h = k32.LoadLibraryExW(exe, None, LOAD_LIBRARY_AS_DATAFILE)
    print("handle:", hex(h or 0))
    if not h:
        print("LOAD_FAIL gle=", ctypes.GetLastError()); return
    types = []
    def tcb(hm, t, lp):
        types.append(ctypes.cast(t, ctypes.c_void_p).value)
        return True
    ok = k32.EnumResourceTypesW(h, ENUMPROC(tcb), 0)
    print("EnumTypes ok=", bool(ok), "gle=", ctypes.GetLastError(), "types=", [type_name(ctypes.c_void_p(t)) for t in types])
    for t in types:
        names = []
        def ncb(hm, tt, n, lp):
            names.append(name_str(n))
            return True
        k32.EnumResourceNamesW(h, ctypes.c_void_p(t), ENUMPROC(ncb), 0)
        tn = type_name(ctypes.c_void_p(t))
        print(f"type {tn}: names={names[:8]}{'...' if len(names) > 8 else ''}")
        if tn.startswith("ICON(3)") or tn.startswith("GROUP_ICON(14)") or tn.startswith("RCDATA(10)"):
            for n in names:
                if n.isdigit() or tn.startswith("GROUP_ICON"):
                    arg = ctypes.c_void_p(int(n)) if n.isdigit() else n
                    res = k32.FindResourceW(h, arg, ctypes.c_void_p(t))
                    sz = k32.SizeofResource(h, res) if res else 0
                    if res and sz:
                        hg = k32.LoadResource(h, res); pg = k32.LockResource(hg)
                        data = ctypes.string_at(pg, sz)
                        head = data[:8].hex()
                        print(f"   [{tn}/{n}] size={sz} head={head}")
                        if tn.startswith("ICON(3)") and sz < 200000:
                            fn = f"ai-images/res-{n}.bin"
                            open(fn, "wb").write(data)
main(sys.argv[1])
