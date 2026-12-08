"""Pack rig.json (from the page's exportRig) into mascot.bin, a flat list of named arrays the Rust core reads
without a JSON parser.  python3 tools/pack.py <rig.json> <mascot.bin>
Format: b"MSC1", u32 count, then per entry: u16 name length, name (utf-8, dotted path like "ears.0.tip"),
u8 kind (0 = f32, 1 = u32, 2 = f64), u32 element count, the elements (little-endian)."""
import base64, json, struct, sys

entries = []

def add(name, kind, data):
    entries.append((name, kind, data))

def numbers(v):
    out = []
    def walk(x):
        if isinstance(x, bool): out.append(1.0 if x else 0.0)
        elif isinstance(x, (int, float)): out.append(float(x))
        elif isinstance(x, list):
            for y in x: walk(y)
        else: raise TypeError
    walk(v); return out

def visit(path, v):
    if v is None or isinstance(v, str):
        return
    if isinstance(v, dict) and set(v) in ({"f32"}, {"u32"}):
        k = "f32" if "f32" in v else "u32"
        add(path, 0 if k == "f32" else 1, base64.b64decode(v[k])); return
    if isinstance(v, dict):
        for k, x in v.items(): visit(f"{path}.{k}" if path else k, x)
        return
    if isinstance(v, list) and v and all(isinstance(x, dict) or x is None for x in v):
        add(f"{path}.n", 2, struct.pack("<d", len(v)))
        for i, x in enumerate(v): visit(f"{path}.{i}", x)
        return
    nums = numbers(v)
    add(path, 2, struct.pack(f"<{len(nums)}d", *nums))

visit("", json.load(open(sys.argv[1])))
with open(sys.argv[2], "wb") as f:
    f.write(b"MSC1" + struct.pack("<I", len(entries)))
    for name, kind, data in entries:
        nb = name.encode()
        size = 4 if kind in (0, 1) else 8
        f.write(struct.pack("<H", len(nb)) + nb + struct.pack("<BI", kind, len(data) // size) + data)
print(sys.argv[2], len(entries), "entries")
