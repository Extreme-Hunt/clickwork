"""Makes every Clickwork icon file. Usage: python generate.py <path to render_png.py of the logo-design skill>"""
import os, struct, subprocess, sys

PINK, LIGHT, CORAL, DARK, INK = "#ffd9df", "#ff9fb0", "#ff7f6b", "#c94431", "#17191c"


def svg(b): return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">\n<title>Clickwork</title>\n{b}</svg>\n'
def circle(x, y, r, f): return f'<circle cx="{x}" cy="{y}" r="{r}" fill="{f}"/>\n'
def rect(x, y, w, h, r, f): return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{f}"/>\n'
def line(d, c, w): return f'<path d="{d}" fill="none" stroke="{c}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"/>\n'
def fit(b, s, dx=0, dy=0): return f'<g transform="translate({128 + dx} {128 + dy}) scale({s}) translate(-128 -128)">\n{b}</g>\n'


TAIL = "M128 212V222C128 240 176 240 190 220S222 204 230 214"
TILE = rect(0, 0, 256, 256, 58, PINK)
# Number 12 of docs/icon-concepts.
ART = (line(TAIL, DARK, 9)
       + "".join(circle(x, 72, 33, DARK) + circle(x, 72, 17.5, LIGHT) for x in (74, 182))
       + rect(58, 62, 140, 156.8, 33.6, DARK) + rect(58, 62, 140, 128.8, 33.6, CORAL)
       + rect(121.7, 62, 12.6, 36.4, 0, "#fff") + rect(112.6, 87.2, 30.8, 56, 15.4, "#fff")
       + circle(95.8, 144.6, 7.7, INK) + circle(160.2, 144.6, 7.7, INK) + line("M111.2 157.2Q128 172.6 144.8 157.2", INK, 6.7))
# 16 and 24 px: no face, tail or inner ears, and thicker parts, so that it stays sharp.
SMALL = (TILE + circle(62, 64, 38, DARK) + circle(194, 64, 38, DARK)
         + rect(40, 56, 176, 176, 40, DARK) + rect(40, 56, 176, 140, 40, CORAL) + rect(112, 56, 32, 80, 0, "#fff"))


def hole(x): return f"M{x} 136.9A7.7 7.7 0 1 0 {x} 152.3A7.7 7.7 0 1 0 {x} 136.9Z"


# One colour, for Android's themed icons and trays.
MONO = (line(TAIL, "#000", 9)
        + '<path fill-rule="evenodd" d="M91.6 62H121.7V89.2A15.4 15.4 0 0 0 112.6 102.6V127.8A15.4 15.4 0 0 0 143.4 127.8V102.6A15.4 15.4 0 0 0 134.3 89.2V62H164.4'
          'A33.6 33.6 0 0 1 198 95.6V185.2A33.6 33.6 0 0 1 164.4 218.8H91.6A33.6 33.6 0 0 1 58 185.2V95.6A33.6 33.6 0 0 1 91.6 62Z' + hole(95.8) + hole(160.2) + 'M108 155Q128 184 148 155Q128 169 108 155Z"/>\n'
        + '<path d="M49 93.4A33 33 0 1 1 103.5 57H91.6A43 43 0 0 0 49 93.4ZM207 93.4A33 33 0 1 0 152.5 57H164.4A43 43 0 0 1 207 93.4Z"/>\n')

FILES = {
    "clickwork.svg": TILE + ART, "clickwork-small.svg": SMALL, "clickwork-mono.svg": MONO,
    "macos/clickwork-macos.svg": fit(TILE + ART, .805),
    "android/foreground.svg": fit(ART, .53, -3, -5),
    "android/background.svg": f'<rect width="256" height="256" fill="{PINK}"/>\n',
    "android/monochrome.svg": fit(MONO, .53, -3, -5)}


def read(p):
    with open(p, "rb") as f: return f.read()
def write(p, d):
    os.makedirs(os.path.dirname(p) or ".", exist_ok=True)
    with open(p, "wb") as f: f.write(d)
def png(src, out, n):
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    subprocess.run([sys.executable, sys.argv[1], src, "-o", out, "--size", str(n)], check=True, stdout=subprocess.DEVNULL, timeout=60)


for name, body in FILES.items(): write(name, svg(body).encode())

for n in (16, 24, 32, 48, 64, 128, 256, 512):
    png("clickwork-small.svg" if n < 32 else "clickwork.svg", f"linux/{n}x{n}/clickwork.png", n)

sizes = (16, 24, 32, 48, 64, 128, 256)
data = [read(f"linux/{n}x{n}/clickwork.png") for n in sizes]
head, offset = struct.pack("<3H", 0, 1, len(sizes)), 6 + 16 * len(sizes)
for n, d in zip(sizes, data):
    head += struct.pack("<4B2H2I", n % 256, n % 256, 0, 0, 1, 32, len(d), offset)
    offset += len(d)
write("windows/clickwork.ico", head + b"".join(data))

body = b""
for n, tags in ((32, ("ic11",)), (64, ("ic12",)), (128, ("ic07",)), (256, ("ic08", "ic13")), (512, ("ic09", "ic14")), (1024, ("ic10",))):
    png("macos/clickwork-macos.svg", "macos/tmp.png", n)
    d = read("macos/tmp.png")
    for t in tags: body += t.encode() + struct.pack(">I", len(d) + 8) + d
os.remove("macos/tmp.png")
write("macos/clickwork.icns", b"icns" + struct.pack(">I", len(body) + 8) + body)

for k in ("foreground", "background", "monochrome"): png(f"android/{k}.svg", f"android/{k}.png", 432)
