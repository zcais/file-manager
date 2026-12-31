import sys
from PIL import Image

def luminance(px):
    r, g, b = px[:3]
    return 0.2126 * r + 0.7152 * g + 0.0722 * b

def check(path):
    img = Image.open(path).convert("RGB")
    report = {}
    for size in (16, 24, 32):
        im = img.resize((size, size), Image.LANCZOS)
        cx, cy = size // 2, size // 2
        # 中心区域（纸张主体）与背景采样（左上角内缩处）
        center_px = [luminance(im.getpixel((x, y))) for x in range(cx - 1, cx + 1) for y in range(cy - 1, cy + 1)]
        bg_px = [luminance(im.getpixel((max(1, size // 6), max(1, size // 6))))]
        center = sum(center_px) / len(center_px)
        bg = sum(bg_px) / len(bg_px)
        report[size] = round(abs(center - bg), 1)
    return report

for p in sys.argv[1:]:
    print(p, "center-vs-bg luminance diff:", check(p))
