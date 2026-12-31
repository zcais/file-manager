import struct, sys, io

exe_path, outdir = sys.argv[1], sys.argv[2]
data = open(exe_path, "rb").read()
pe_off = int.from_bytes(data[0x3C:0x40], "little")
nsec = int.from_bytes(data[pe_off + 6:pe_off + 8], "little")
opt_size = int.from_bytes(data[pe_off + 20:pe_off + 22], "little")
sec_off = pe_off + 24 + opt_size
rsrc_va = rsrc_raw = rsrc_vsize = None
for i in range(nsec):
    o = sec_off + i * 40
    name = data[o:o + 8].rstrip(b"\x00").decode(errors="replace")
    if name == ".rsrc":
        rsrc_va = int.from_bytes(data[o + 12:o + 16], "little")
        rsrc_vsize = int.from_bytes(data[o + 8:o + 12], "little")
        rsrc_raw = int.from_bytes(data[o + 20:o + 24], "little")
if rsrc_va is None:
    print("NO .rsrc"); sys.exit(1)

def rva2off(rva):
    return rva - rsrc_va + rsrc_raw

def walk(entry_off, path, cb, depth=0):
    if depth > 3: return
    n_entries = int.from_bytes(data[entry_off + 12:entry_off + 14], "little") + int.from_bytes(data[entry_off + 14:entry_off + 16], "little")
    for i in range(n_entries):
        e = entry_off + 16 + i * 8
        name_int = int.from_bytes(data[e:e + 4], "little")
        off_int = int.from_bytes(data[e + 4:e + 8], "little")
        is_dir = bool(off_int & 0x80000000)
        ident = name_int & 0x7FFFFFFF
        if name_int & 0x80000000:
            str_off = rsrc_raw + ident
            slen = int.from_bytes(data[str_off:str_off + 2], "little")
            label = data[str_off + 2:str_off + 2 + slen * 2].decode("utf-16-le", errors="replace")
        else:
            label = str(ident)
        if is_dir:
            walk(rsrc_raw + (off_int & 0x7FFFFFFF), path + [label], cb, depth + 1)
        else:
            data_entry = rsrc_raw + (off_int & 0x7FFFFFFF)
            va = int.from_bytes(data[data_entry:data_entry + 4], "little")
            size = int.from_bytes(data[data_entry + 4:data_entry + 8], "little")
            cb(path + [label], rva2off(va), size)

def cb(path, off, size):
    if len(path) != 3: return
    rt, rname, rlang = path
    if rt == "3" or rt == "14":
        blob = data[off:off + size]
        head = blob[:8].hex()
        print(f"RT[{rt}] name={rname} size={size} head={head}")
        open(f"{outdir}/pe-rt{rt}-{rname}.bin", "wb").write(blob)

walk(rsrc_raw, [], cb)
print("done")
