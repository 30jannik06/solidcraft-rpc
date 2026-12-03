"""Rasterise the app logo into assets/solidcraft-rpc.ico and assets/discord-asset-1024.png (no dependencies).

Run:  python assets/make_icon.py
"""
import struct
from pathlib import Path

import math


def circle(cx, cy, r, n=64):
    return [(cx + r * math.cos(2 * math.pi * i / n), cy + r * math.sin(2 * math.pi * i / n)) for i in range(n)]


# Original artwork (own drawing, SolidCraft-like blues): an isometric cube with a
# milled pocket on top and a green "live" dot. Drawn back to front.
POLYS = [
    ("#51adff", [(512, 130), (850, 325), (512, 520), (174, 325)]),   # top
    ("#1d63c6", [(512, 247), (647, 325), (512, 403), (377, 325)]),   # pocket in top face
    ("#1c77e8", [(174, 325), (512, 520), (512, 910), (174, 715)]),   # left
    ("#124596", [(512, 520), (850, 325), (850, 715), (512, 910)]),   # right
    ("#ffffff", circle(800, 790, 150)),
    ("#22c55e", circle(800, 790, 112)),
]
SS = 4  # supersampling per axis (icon sizes)


def rgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


def inside(poly, x, y):
    c = False
    j = len(poly) - 1
    for i in range(len(poly)):
        xi, yi = poly[i]
        xj, yj = poly[j]
        if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi:
            c = not c
        j = i
    return c


def render(size, ss=SS):
    scale = 1024 / size
    pix = []
    for py in range(size):
        for px in range(size):
            r = g = b = a = 0
            for sy in range(ss):
                for sx in range(ss):
                    x = (px + (sx + 0.5) / ss) * scale
                    y = (py + (sy + 0.5) / ss) * scale
                    for col, poly in reversed(POLYS):
                        if inside(poly, x, y):
                            cr, cg, cb = rgb(col)
                            r += cr; g += cg; b += cb; a += 1
                            break
            n = ss * ss
            if a:
                pix.append((r // a, g // a, b // a, 255 * a // n))
            else:
                pix.append((0, 0, 0, 0))
    return pix


def bmp_entry(size):
    pix = render(size)
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    rows = []
    for y in range(size - 1, -1, -1):  # bottom-up
        for x in range(size):
            r, g, b, a = pix[y * size + x]
            rows.append(struct.pack("BBBB", b, g, r, a))
    mask_row = ((size + 31) // 32) * 4
    mask = b"\x00" * (mask_row * size)
    return header + b"".join(rows) + mask


def png_entry(size, ss=SS):
    import zlib

    pix = render(size, ss)
    raw = b"".join(
        b"\x00" + b"".join(struct.pack("BBBB", *pix[y * size + x]) for x in range(size))
        for y in range(size)
    )

    def chunk(tag, data):
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def main():
    sizes = [16, 24, 32, 48, 256]
    entries = [png_entry(s) if s >= 128 else bmp_entry(s) for s in sizes]
    out = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    for s, data in zip(sizes, entries):
        out += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    out += b"".join(entries)
    Path(__file__).with_name("discord-asset-1024.png").write_bytes(png_entry(1024, 2))
    print("wrote discord-asset-1024.png")
    path = Path(__file__).with_name("solidcraft-rpc.ico")
    path.write_bytes(out)
    print(f"wrote {path} ({len(out)} bytes)")


if __name__ == "__main__":
    main()
