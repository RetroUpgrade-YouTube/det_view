
from PIL import Image
import os, subprocess
d = r'E:\vscode\ACDSee\rustviewer\tests\samples'
magick = r'C:\Program Files\ImageMagick-7.1.2-Q16-HDRI\magick.exe'

def make(name, w, h):
    im = Image.new('RGB', (w, h))
    px = im.load()
    for y in range(h):
        for x in range(w):
            px[x, y] = ((x * 20) & 255, (y * 30) & 255, 100)
    p = os.path.join(d, name + '.png')
    im.save(p)
    subprocess.run([magick, p, '-define', 'wpg:compression=none',
                    os.path.join(d, name + '.wpg')], check=True)
    return open(os.path.join(d, name + '.wpg'), 'rb').read()

for (nm, w, h) in [('w4x2', 4, 2), ('w4x3', 4, 3), ('w8x2', 8, 2)]:
    data = make(nm, w, h)
    head = ' '.join('%02X' % c for c in data[0x10:0x30])
    print('%-6s %dx%d  len=%-4d  from 0x10: %s' % (nm, w, h, len(data), head))
