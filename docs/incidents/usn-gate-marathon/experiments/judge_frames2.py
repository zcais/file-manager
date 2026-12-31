import io, sys
from PIL import Image, ImageChops

ref_dark = Image.open("ai-images/logo-dark-1798542797681-2.png").convert("RGBA").resize((32, 32), Image.LANCZOS)
ref_old = Image.open("ai-images/logo-candidate-1798542485387-1.png").convert("RGBA").resize((32, 32), Image.LANCZOS)

def mae(a, b):
    diff = ImageChops.difference(a.convert("RGB"), b.convert("RGB"))
    px = list(diff.getdata())
    return sum(sum(p) for p in px) / (len(px) * 3)

d = open("ai-images/pe-rt3-3.bin", "rb").read()
frame = Image.open(io.BytesIO(d)).convert("RGBA").resize((32, 32), Image.LANCZOS)

bg = Image.new("RGBA", (32, 32), (255, 255, 255, 255))
comp = lambda im: Image.alpha_composite(bg, im).convert("RGB")

m_dark = mae(comp(frame), comp(ref_dark))
m_old = mae(comp(frame), comp(ref_old))
print(f"exe-frame vs DARK: {m_dark:.1f}/255 | vs OLD: {m_old:.1f}/255 -> {'DARK' if m_dark < m_old else 'OLD'}")
