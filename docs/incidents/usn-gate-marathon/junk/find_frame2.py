import sys, io
from PIL import Image
import numpy as np

def png32_from_source(src):
    img = Image.open(src).convert("RGBA").resize((32, 32), Image.LANCZOS)
    buf = io.BytesIO()
    img.save(buf, format="PNG")
    return buf.getvalue()

exe = open(sys.argv[1], "rb").read()
for label, src in (("dark", sys.argv[2]), ("old", sys.argv[3])):
    raw = png32_from_source(src)
    hit = exe.find(raw)
    print(f"{label} 32px PNG ({len(raw)}B): {'FOUND @' + str(hit) if hit >= 0 else 'NOT in exe'}")
