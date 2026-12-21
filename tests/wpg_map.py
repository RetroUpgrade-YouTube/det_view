
import subprocess, re
d = r'E:\vscode\ACDSee\rustviewer\tests\samples'
magick = r'C:\Program Files\ImageMagick-7.1.2-Q16-HDRI\magick.exe'

def im_pixels(path):
    out = subprocess.run([magick, path, 'txt:-'], capture_output=True, text=True, check=True).stdout
    px = {}
    for line in out.splitlines():
        m = re.match(r'(\d+),(\d+):\s+\((\d+),(\d+),(\d+)', line)
        if m:
            x, y, r, g, b = map(int, m.groups())
            px[(x, y)] = (r, g, b)
    return px

data = open(d + r'\ref.wpg', 'rb').read()
print('file bytes:', len(data))
px = im_pixels(d + r'\ref.wpg')
print('IM says pixel(0,1) =', px[(0, 1)], ' pixel(1,0) =', px[(1, 0)])

# find, for each pixel, where its three channel values sit in the file
for (x, y), (r, g, b) in list(px.items())[:4]:
    want = sorted([r, g, b])
    hits = []
    for i in range(len(data) - 2):
        trio = data[i:i+3]
        if sorted(trio) == want:
            hits.append((i, tuple(trio)))
    print('pixel', (x, y), 'rgb', (r, g, b), '-> byte offsets/triples:', hits[:4])
