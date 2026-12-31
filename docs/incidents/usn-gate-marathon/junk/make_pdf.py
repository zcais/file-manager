# -*- coding: utf-8 -*-
"""生成最小合法 PDF，用于预览功能验证"""
import os

objs = [
    b"1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n",
    b"2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n",
    b"3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>endobj\n",
]
stream = b"BT /F1 24 Tf 72 770 Td (PDF Preview Test - OK) Tj ET"
objs.append(
    b"4 0 obj<</Length " + str(len(stream)).encode() + b">>stream\n" + stream + b"\nendstream endobj\n"
)
objs.append(b"5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\n")

out = b"%PDF-1.4\n"
offsets = []
for o in objs:
    offsets.append(len(out))
    out += o
xref = len(out)
out += b"xref\n0 " + str(len(objs) + 1).encode() + b"\n0000000000 65535 f \n"
for off in offsets:
    out += ("%010d 00000 n \n" % off).encode()
out += (
    b"trailer<</Size "
    + str(len(objs) + 1).encode()
    + b"/Root 1 0 R>>\nstartxref\n"
    + str(xref).encode()
    + b"\n%%EOF"
)

path = os.path.join(os.path.dirname(__file__), "preview-test.pdf")
with open(path, "wb") as f:
    f.write(out)
print("pdf bytes:", len(out), "->", path)
