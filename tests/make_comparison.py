
from PIL import Image, ImageDraw, ImageFont
import os

original = r'E:\vscode\ACDSee\orig-browser5.png'   # ACDSee v3.1, real UI
ours     = r'E:\vscode\ACDSee\shot-final.png'      # acdview
if not os.path.exists(ours):
    ours = r'E:\vscode\ACDSee\shot-batch.png'

W = 1000
def load(p, label):
    im = Image.open(p).convert('RGB')
    s = W / im.width
    im = im.resize((W, int(im.height * s)), Image.LANCZOS)
    pad = 34
    canvas = Image.new('RGB', (W, im.height + pad), (24, 24, 26))
    canvas.paste(im, (0, pad))
    d = ImageDraw.Draw(canvas)
    try:
        font = ImageFont.truetype('C:\\Windows\\Fonts\\segoeui.ttf', 20)
    except Exception:
        font = ImageFont.load_default()
    d.text((10, 7), label, fill=(240, 240, 240), font=font)
    return canvas

a = load(original, 'ACDSee 3.1 (original, 2001) - E:\\vscode\\ACDSee\\bench-photos')
b = load(ours, 'acdview (clean-room, x64) - same folder')

gap = 16
out = Image.new('RGB', (W, a.height + gap + b.height), (12, 12, 14))
out.paste(a, (0, 0))
out.paste(b, (0, a.height + gap))
dest = r'E:\vscode\ACDSee\comparison.png'
out.save(dest)
print('wrote', dest, out.size)
