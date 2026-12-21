"""Draw the GemCraft icon (the same gem as the window icon in src/main.rs)
into assets/icon: gemcraft.ico for Windows, PNGs for Linux and macOS.

Pure standard library, so it runs anywhere Python 3 does:
    python scripts/make_icons.py
"""
import os
import struct
import zlib

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "icon")
BACKGROUND = (18, 25, 34)
LIGHT = (116, 231, 210)
SHADE = (71, 174, 164)


def sample(x, y):
    """Colour at a point in the 64-unit design square, or None outside the tile."""
    # Rounded-square tile, corner radius 12 units.
    cx, cy = min(max(x, 12), 52), min(max(y, 12), 52)
    if (x - cx) ** 2 + (y - cy) ** 2 > 12 ** 2:
        return None
    fx, fy = x - 32.0, y - 27.5
    if fy < 0:
        inside = fy >= -17 and abs(fx) < 26 + fy * 0.5
    else:
        inside = fy < 29 and abs(fx) < 26 * (1 - fy / 29)
    if not inside:
        return BACKGROUND
    return SHADE if fx > 0 else LIGHT


def render(size, grid=4):
    rows = []
    for py in range(size):
        row = bytearray([0])
        for px in range(size):
            total = [0, 0, 0, 0]
            for sy in range(grid):
                for sx in range(grid):
                    c = sample(
                        (px + (sx + 0.5) / grid) * 64 / size,
                        (py + (sy + 0.5) / grid) * 64 / size,
                    )
                    if c is not None:
                        total[0] += c[0]
                        total[1] += c[1]
                        total[2] += c[2]
                        total[3] += 255
            n = grid * grid
            alpha = total[3] // n
            if alpha:
                covered = total[3] // 255
                row += bytes([total[0] // covered, total[1] // covered, total[2] // covered, alpha])
            else:
                row += b"\0\0\0\0"
        rows.append(bytes(row))
    raw = b"".join(rows)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def main():
    os.makedirs(OUT, exist_ok=True)
    for size in (256, 512, 1024):
        with open(os.path.join(OUT, f"gemcraft-{size}.png"), "wb") as f:
            f.write(render(size, 2 if size > 256 else 4))
    sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
    images = [render(s) for s in sizes]
    header = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    entries = b""
    for s, data in zip(sizes, images):
        entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    with open(os.path.join(OUT, "gemcraft.ico"), "wb") as f:
        f.write(header + entries + b"".join(images))


if __name__ == "__main__":
    main()
