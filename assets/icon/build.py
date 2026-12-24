"""Draws flyleaf.ico and flyleaf.icns from the SVGs beside it, using headless Chrome: python assets/icon/build.py"""
import base64, json, pathlib, re, struct, subprocess, tempfile

HERE = pathlib.Path(__file__).parent
CHROME = r"C:\Program Files\Google\Chrome\Application\chrome.exe"
# Icon size to the drawing it comes from: small sizes have their own, set on whole pixels.
SIZES = {16: 16, 20: 20, 24: 24, 32: 32, 40: 40, 48: 24, 64: 32, 128: 256, 256: 256}
# A Mac's icon is one drawing at every size, under the names Apple gave each. The second of a pair is for Retina.
MAC = {16: ["icp4"], 32: ["icp5", "ic11"], 64: ["ic12"], 128: ["ic07"], 256: ["ic08", "ic13"], 512: ["ic09", "ic14"],
       1024: ["ic10"]}


def svg(name):
    return base64.b64encode((HERE / f"flyleaf-{name}.svg").read_bytes()).decode()


# What to call it, how big, the drawing, and whether it's wanted as a PNG or as bare pixels.
jobs = [[f"win{n}", n, svg(src), n == 256] for n, src in SIZES.items()]
jobs += [[f"mac{n}", n, svg("mac"), True] for n in MAC]
page = """<body><script>
(async () => { const out = {};
for (const [name, n, svg, png] of JOBS) {
  const i = new Image(n, n); i.src = 'data:image/svg+xml;base64,' + svg; await i.decode();
  const c = document.createElement('canvas'); c.width = c.height = n;
  const g = c.getContext('2d'); g.drawImage(i, 0, 0, n, n);
  out[name] = png ? c.toDataURL('image/png').split(',')[1]
    : btoa(Array.from(g.getImageData(0, 0, n, n).data, b => String.fromCharCode(b)).join(''));
}
document.body.innerHTML = '<pre>' + JSON.stringify(out) + '</pre>'; })();
</script>""".replace("JOBS", json.dumps(jobs), 1)

with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
    html = pathlib.Path(tmp, "icon.html")
    html.write_text(page, encoding="utf-8")
    dom = subprocess.run(
        [CHROME, "--headless", "--disable-gpu", f"--user-data-dir={tmp}/profile", "--virtual-time-budget=5000",
         "--dump-dom", html.as_uri()], capture_output=True, text=True, check=True).stdout
images = json.loads(re.search(r"<pre>(.*?)</pre>", dom, re.S)[1])


def bitmap(n, rgba):
    """32-bit BMP without its file header, bottom row first, then an empty 1-bit mask."""
    rows = [rgba[y * n * 4:(y + 1) * n * 4] for y in reversed(range(n))]
    pixels = b"".join(bytes((r[i + 2], r[i + 1], r[i], r[i + 3])) for r in rows for i in range(0, n * 4, 4))
    mask = bytes((n + 31) // 32 * 4 * n)
    return struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, len(pixels), 0, 0, 0, 0) + pixels + mask


blobs = []
for n in SIZES:
    raw = base64.b64decode(images[f"win{n}"])
    blobs.append((n, raw if n == 256 else bitmap(n, raw)))
at = 6 + 16 * len(blobs)
head = struct.pack("<HHH", 0, 1, len(blobs))
for n, b in blobs:
    head += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(b), at)
    at += len(b)
(HERE / "flyleaf.ico").write_bytes(head + b"".join(b for _, b in blobs))
print("flyleaf.ico", at, "bytes")

icons = b""
for n, names in MAC.items():
    png = base64.b64decode(images[f"mac{n}"])
    icons += b"".join(name.encode() + struct.pack(">I", len(png) + 8) + png for name in names)
(HERE / "flyleaf.icns").write_bytes(b"icns" + struct.pack(">I", len(icons) + 8) + icons)
print("flyleaf.icns", len(icons) + 8, "bytes")
