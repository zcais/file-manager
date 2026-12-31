# 从运行中窗口读回实际生效的窗口图标（任务栏/标题栏图标的真实来源），存为 PNG 供比对
import ctypes
import ctypes.wintypes as wt
import sys
from PIL import Image

user32 = ctypes.windll.user32
gdi32 = ctypes.windll.gdi32

target_pid = int(sys.argv[1])
out_prefix = sys.argv[2] if len(sys.argv) > 2 else "captured_icon"

windows = []

@ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)
def enum_cb(hwnd, _lp):
    p = wt.DWORD()
    user32.GetWindowThreadProcessId(hwnd, ctypes.byref(p))
    if p.value == target_pid and user32.IsWindowVisible(hwnd):
        title = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(hwnd, title, 256)
        windows.append((hwnd, title.value))
    return True

user32.EnumWindows(enum_cb, 0)
if not windows:
    print("no visible window for pid", target_pid)
    sys.exit(1)

user32.GetClassLongPtrW.restype = ctypes.c_ssize_t
user32.SendMessageW.restype = ctypes.c_ssize_t

WM_GETICON = 0x7F
GCLP_HICON = -14
GCLP_HICONSM = -34

for hwnd, title in windows:
    got = None
    for wparam, getter, gcl in [(1, "send", 0), (0, "send", 0), (2, "send", 0),
                                (0, "class", GCLP_HICON), (0, "class", GCLP_HICONSM)]:
        if getter == "send":
            h = user32.SendMessageW(hwnd, WM_GETICON, wparam, 0)
        else:
            h = user32.GetClassLongPtrW(hwnd, gcl)
        if h:
            got = h
            break
    if not got:
        print(f"hwnd={hwnd} title={title!r}: no icon handle found")
        continue

    class ICONINFO(ctypes.Structure):
        _fields_ = [("fIcon", wt.BOOL), ("xHotspot", wt.DWORD),
                    ("yHotspot", wt.DWORD), ("hbmMask", wt.HBITMAP), ("hbmColor", wt.HBITMAP)]

    ii = ICONINFO()
    if not user32.GetIconInfo(got, ctypes.byref(ii)):
        print("GetIconInfo failed")
        continue

    class BITMAP(ctypes.Structure):
        _fields_ = [("bmType", wt.LONG), ("bmWidth", wt.LONG), ("bmHeight", wt.LONG),
                    ("bmWidthBytes", wt.LONG), ("bmPlanes", wt.WORD), ("bmBitsPixel", wt.WORD),
                    ("bmBits", wt.LPVOID)]

    bmp = BITMAP()
    if not gdi32.GetObjectW(ii.hbmColor, ctypes.sizeof(BITMAP), ctypes.byref(bmp)):
        print("GetObject failed")
        continue
    w, hgt = bmp.bmWidth, bmp.bmHeight
    size = w * hgt * 4
    buf = ctypes.create_string_buffer(size)

    class BITMAPINFOHEADER(ctypes.Structure):
        _fields_ = [("biSize", wt.DWORD), ("biWidth", wt.LONG), ("biHeight", wt.LONG),
                    ("biPlanes", wt.WORD), ("biBitCount", wt.WORD), ("biCompression", wt.DWORD),
                    ("biSizeImage", wt.DWORD), ("biXPelsPerMeter", wt.LONG),
                    ("biYPelsPerMeter", wt.LONG), ("biClrUsed", wt.DWORD), ("biClrImportant", wt.DWORD)]

    bih = BITMAPINFOHEADER(40, w, -hgt, 1, 32, 0, 0, 0, 0, 0, 0)
    gdi32.GetDIBits(user32.GetDC(0), ii.hbmColor, 0, hgt, buf, ctypes.byref(bih), 0)
    img = Image.frombuffer("RGBA", (w, hgt), buf.raw, "raw", "BGRA", 0, 1)
    out = f"{out_prefix}_{w}x{hgt}.png"
    img.save(out)
    # 主色统计（数值化证据：苔绿占比）
    px = [p for p in img.convert("RGB").getdata() if sum(p) < 720]
    green = sum(1 for r, g, b in px if g >= r >= b and g - b > 8)
    print(f"hwnd={hwnd} title={title!r} icon={w}x{hgt} -> {out} (dark-pixels={len(px)}, moss-ish={green})")
    gdi32.DeleteObject(ii.hbmMask)
    gdi32.DeleteObject(ii.hbmColor)
