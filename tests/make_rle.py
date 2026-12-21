
import struct, subprocess, os
d = r'E:\vscode\ACDSee\rustviewer\tests\samples'
magick = r'C:\Program Files\ImageMagick-7.1.2-Q16-HDRI\magick.exe'

def rle_encode(path, w, h, pixels):
    """pixels[y][x] = (r, g, b), emitted per the Utah RLE opcode grammar."""
    out = bytearray()
    out += b'\x52\xcc'                     # magic "R" 0xCC
    out += struct.pack('<hh', 0, 0)        # page x, y
    out += struct.pack('<hh', w, h)        # columns, rows
    out += bytes([0x02, 3, 8, 0, 0])       # flags=no-bg, 3 planes, 8bpp, 0 colormaps, maplen 0
    out += bytes([0x00])                   # dummy byte that flags&0x02 consumes
    S_COLOR, S_BYTES, S_SKIP, S_EOF = 0x02, 0x05, 0x01, 0x07
    # IM's decoder stores the first emitted row at the bottom, so emit bottom-up
    for y in range(h - 1, -1, -1):
        for plane in range(3):
            out += bytes([S_COLOR, plane])
            out += bytes([S_BYTES, w - 1])
            for x in range(w):
                out.append(pixels[y][x][plane])
            if w % 2 == 1:
                out.append(0x00)           # pad when count is odd
        out += bytes([S_SKIP, 1])
    out += bytes([S_EOF])
    open(path, 'wb').write(bytes(out))
    return len(out)

w, h = 4, 2
pix = [[((x * 40) & 255, (y * 60) & 255, 200) for x in range(w)] for y in range(h)]
n = rle_encode(os.path.join(d, 'utah.rle'), w, h, pix)
print('wrote utah.rle', n, 'bytes')

out = subprocess.run([magick, os.path.join(d, 'utah.rle'), 'txt:-'],
                     capture_output=True, text=True)
print('IM exit', out.returncode)
print(out.stdout[:400])
print('IM stderr:', out.stderr.strip()[:300])
