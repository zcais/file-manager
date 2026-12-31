from PIL import Image, ImageChops
import sys

cap = Image.open("ai-images/taskbar-verify.png").convert("RGBA")
ref = Image.open("ai-images/logo-candidate-1798542485387-1.png").convert("RGBA").resize((32, 32), Image.LANCZOS)

# Windows 图标捕获无 alpha 通道时补白底再比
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
print(f"captured={cap.size} mean_abs_diff={mae:.1f}/255 ({'MATCH' if mae < 30 else 'MISMATCH'})")
cap_rgb.save("ai-images/taskbar-verify-flat.png")
