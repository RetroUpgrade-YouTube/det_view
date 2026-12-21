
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
    data = open(os.path.join(d, name + '.wpg'), 'rb').read()
    print(name, w, 'x', h, 'size', len(data))
    return data

a = make('wpg_a', 4, 2)
b = make('wpg_b', 8, 3)

def dump(tag, data, upto=96):
    print('---', tag)
    for i in range(0, min(upto, len(data)), 16):
        chunk = data[i:i+16]
        print('%04X  %s' % (i, ' '.join('%02X' % c for c in chunk)))

dump('A 4x2', a)
dump('B 8x3', b)
