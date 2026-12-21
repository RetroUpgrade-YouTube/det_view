
import struct, subprocess, os
from PIL import Image
d = r'E:\vscode\ACDSee\rustviewer\tests\samples'
magick = r'C:\Program Files\ImageMagick-7.1.2-Q16-HDRI\magick.exe'
acdview = r'E:\vscode\ACDSee\rustviewer\target\release\acdview.exe'

S_COLOR, S_BYTES, S_RUN, S_SKIP, S_EOF, LONG = 0x02, 0x05, 0x06, 0x01, 0x07, 0x40

def enc(path, w, h, pix):
    out = bytearray(b'\x52\xcc')
    out += struct.pack('<hhhh', 0, 0, w, h)
    out += bytes([0x02, 3, 8, 0, 0])
    out += bytes([0x00])
    for y in range(h - 1, -1, -1):          # bottom-up stream
        for plane in range(3):
            out += bytes([S_COLOR, plane])
            row = [pix[y][x][plane] for x in range(w)]
            if len(set(row)) == 1:          # uniform -> RUN_DATA
                n = len(row) - 1
                if n > 255:
                    out += bytes([S_RUN | LONG, 0x00]) + struct.pack('<h', n)
                else:
                    out += bytes([S_RUN, n])
                out += bytes([row[0]])
            else:                            # literal -> BYTE_DATA, long form when wide
                n = len(row) - 1
                if n > 255:
                    out += bytes([S_BYTES | LONG, 0x00]) + struct.pack('<h', n)
                else:
                    out += bytes([S_BYTES, n])
                out += bytes(row)
                if len(row) % 2 == 1:
                    out += b'\x00'
        out += bytes([S_SKIP, 1])
    out += bytes([S_EOF])
    open(path, 'wb').write(bytes(out))
    return len(out)

w, h = 300, 40
pix = [[( (x*7)&255, (y*11)&255, 128 if (y < 20) else 40 ) for x in range(w)] for y in range(h)]
# a uniform band so RUN_DATA gets exercised too
for y in range(5, 9):
    for x in range(w):
        pix[y][x] = (10, 20, 30)

n = enc(os.path.join(d, 'big.rle'), w, h, pix)
print('encoded big.rle', n, 'bytes for', w, 'x', h)

rle = os.path.join(d, 'big.rle')
subprocess.run([magick, rle, os.path.join(d, 'big_im.png')], check=True)
subprocess.run([acdview, 'convert', rle, os.path.join(d, 'big_mine.png')], check=True)

a = Image.open(os.path.join(d, 'big_im.png')).convert('RGB')
b = Image.open(os.path.join(d, 'big_mine.png')).convert('RGB')
print('IM size', a.size, 'mine size', b.size)
if a.size != b.size:
    print('SIZE MISMATCH')
else:
    diff = 0
    worst = 0
    for y in range(a.size[1]):
        for x in range(a.size[0]):
            pa, pb = a.getpixel((x, y)), b.getpixel((x, y))
            if pa != pb:
                diff += 1
                worst = max(worst, max(abs(pa[i]-pb[i]) for i in range(3)))
    print('mismatched pixels:', diff, 'of', a.size[0]*a.size[1], ' worst channel delta:', worst)
    print('sample IM  (0,0)=%s (150,25)=%s' % (a.getpixel((0,0)), a.getpixel((150,25))))
    print('sample mine(0,0)=%s (150,25)=%s' % (b.getpixel((0,0)), b.getpixel((150,25))))