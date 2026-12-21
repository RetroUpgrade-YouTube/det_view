
from PIL import Image
import os
d = r'E:\vscode\ACDSee\rustviewer\tests\samples'

# 1) an image encoded by an INDEPENDENT implementation (Pillow), not by my generator
im = Image.new('RGB', (4, 2))
px = im.load()
for y in range(2):
    for x in range(4):
        px[x, y] = (x * 40, y * 60, 200)
im.save(os.path.join(d, 'pil.pcx'))
im.save(os.path.join(d, 'pil.bmp'))

# DIB = BMP minus its 14-byte BITMAPFILEHEADER
data = open(os.path.join(d, 'pil.bmp'), 'rb').read()
open(os.path.join(d, 'pil.dib'), 'wb').write(data[14:])

# 2) does an independent parser accept MY hand-built PSDs, and agree on pixels?
for name in ('raw.psd', 'rle.psd'):
    p = os.path.join(d, name)
    try:
        i = Image.open(p)
        print(name, 'Pillow sees', i.size, i.mode, 'pixel(0,1)=', i.getpixel((0, 1)))
    except Exception as e:
        print(name, 'Pillow FAILED:', type(e).__name__, e)

# 3) what does Pillow say the PCX it just wrote contains?
i = Image.open(os.path.join(d, 'pil.pcx'))
print('pil.pcx', i.size, i.mode, 'pixel(1,0)=', i.getpixel((1, 0)))
print('written', [f for f in ('pil.pcx', 'pil.bmp', 'pil.dib')
                  if os.path.exists(os.path.join(d, f))])
