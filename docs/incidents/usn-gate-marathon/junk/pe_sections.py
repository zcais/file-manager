import struct, sys

data = open(sys.argv[1], "rb").read()
print("size", len(data))
pe_off = int.from_bytes(data[0x3c:0x40], "little")
sig = data[pe_off:pe_off + 4]
print("pe_off", hex(pe_off), sig)
nsec = int.from_bytes(data[pe_off + 6:pe_off + 8], "little")
opt_size = int.from_bytes(data[pe_off + 20:pe_off + 22], "little")
sec_off = pe_off + 24 + opt_size
for i in range(nsec):
    o = sec_off + i * 40
    name = data[o:o + 8].rstrip(b"\x00").decode(errors="replace")
    vsize = int.from_bytes(data[o + 8:o + 12], "little")
    rawsz = int.from_bytes(data[o + 16:o + 20], "little")
    print(f"sec {name:10} vsize={vsize:>9} raw={rawsz:>9}")
