
from PIL import Image, ImageChops
a = Image.open(r'E:\vscode\ACDSee\lv-a.png').convert('RGB')
b = Image.open(r'E:\vscode\ACDSee\lv-b.png').convert('RGB')
print('sizes', a.size, b.size)
# the preview pane is the right third of the window
w, h = a.size
box = (int(w*0.66), 60, w, h)
pa, pb = a.crop(box), b.crop(box)
diff = ImageChops.difference(pa, pb)
bbox = diff.getbbox()
import numpy as np
arr = np.asarray(diff)
print('changed pixels in preview region:', int((arr.sum(axis=2) > 8).sum()), 'of', arr.shape[0]*arr.shape[1])
print('mean luminance neutral  :', round(float(np.asarray(pa).mean()), 2))
print('mean luminance adjusted :', round(float(np.asarray(pb).mean()), 2))
