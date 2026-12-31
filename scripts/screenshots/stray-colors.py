#!/usr/bin/env python3
"""stray-colors.py <shot.bmp> <#rrggbb> <view> [<width>x<height>...]: lists the shot's parts
of any other color, but for parts of the pixel sizes given, and exits 1 where there are some."""

import struct
import sys
from collections import Counter

# Two steps a channel is rounding, not a color of its own.
ROUNDING_STEPS = 2
LISTED_PARTS = 8


def stray_pixels(path, expected):
    """Each pixel off the expected color, as (x, y): (red, green, blue)."""
    with open(path, "rb") as shot:
        data = shot.read()
    start, = struct.unpack_from("<I", data, 10)
    width, height = struct.unpack_from("<ii", data, 18)
    step = struct.unpack_from("<H", data, 28)[0] // 8
    stride = (width * step + 3) // 4 * 4
    is_off = [bytes(abs(it - channel) > ROUNDING_STEPS for it in range(256))
              for channel in expected]
    strays = {}
    for line in range(abs(height)):
        row = data[start + line * stride : start + line * stride + width * step]
        channels = row[2::step], row[1::step], row[0::step]
        if not any(1 in it.translate(off) for it, off in zip(channels, is_off)):
            continue
        y = line if height < 0 else height - 1 - line
        for x, pixel in enumerate(zip(*channels)):
            if any(off[it] for it, off in zip(pixel, is_off)):
                strays[x, y] = pixel
    return strays


def touching_parts(strays):
    """The stray pixels in groups that touch, corners included."""
    left = set(strays)
    while left:
        part = [left.pop()]
        for x, y in part:
            for near in [(x + dx, y + dy) for dx in (-1, 0, 1) for dy in (-1, 0, 1)]:
                if near in left:
                    left.remove(near)
                    part.append(near)
        yield part


def main():
    path, color, view, *allowed_sizes = sys.argv[1:]
    strays = stray_pixels(path, bytes.fromhex(color.lstrip("#")))
    found = []
    for part in touching_parts(strays):
        across, down = [x for x, _ in part], [y for _, y in part]
        size = f"{max(across) - min(across) + 1}x{max(down) - min(down) + 1}"
        if size not in allowed_sizes:
            commonest = Counter(strays[it] for it in part).most_common(1)[0][0]
            found.append((len(part), min(across), min(down), size, bytes(commonest).hex()))
    if not found:
        return 0
    print(f"{view}: {len(found)} parts of another color")
    for _, x, y, size, commonest in sorted(found, reverse=True)[:LISTED_PARTS]:
        print(f"  {size} pixels at {x},{y}, mostly #{commonest}")
    return 1


if __name__ == "__main__":
    sys.exit(main())
