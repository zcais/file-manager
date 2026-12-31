import sys
from PIL import Image, ImageChops

cap_path, ref_path = sys.argv[1], sys.argv[2]
cap = Image.open(cap_path).convert("RGBA")
ref = Image.open(ref_path).convert("RGBA").resize((32, 32), Image.LANCZOS)

if cap.mode == "RGBA" and cap.getextrema()[3][0] == 255:
    bg = Image.new("RGBA", cap.size, (255, 255, 255, 255))
    cap = Image.alpha_composite(bg, cap)
    ref_bg = Image.new("RGBA", ref.size, (255, 255, 255, 255))
    ref = Image.alpha_composite(ref_bg, ref)

cap_rgb = cap.convert("RGB")
ref_rgb = ref.convert("RGB")
diff = ImageChops.difference(cap_rgb, ref_rgb)
px = list(diff.getdata())
mae = sum(sum(p) for p in px) / (len(px) * 3)

# 中心区域平均亮度：深色版应显著偏暗
cx0, cy0 = cap_rgb.width // 2 - 2, cap_rgb.height // 2 - 2
center_px = [cap_rgb.getpixel((x, y)) for x in range(cx0, cx0 + 4) for y in range(cy0, cy0 + 4)]
center_lum = sum(0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2] for p in center_px) / len(center_px)

print(f"captured={cap.size} mean_abs_diff={mae:.1f}/255 ({'MATCH' if mae < 30 else 'MISMATCH'}) center_lum={center_lum:.0f}/255 ({'DARK' if center_lum < 128 else 'LIGHT'})")
