
import struct
d = r'E:\vscode\ACDSee\rustviewer\tests\samples'
data = open(d + r'\big.rle', 'rb').read()

p = 2
_, _, cols, rows = struct.unpack_from('<hhhh', data, p); p += 8
flags, planes, bpp, nmaps, maplen = data[p], data[p+1], data[p+2], data[p+3], data[p+4]; p += 5
p += 1 if (flags & 0x02) else planes
if planes % 2 == 0: p += 1
p += nmaps * (1 << maplen) * 2
print('cols', cols, 'rows', rows, 'planes', planes, 'data starts at', p)

x = y = plane = 0
pixel_info_length = cols * rows * max(planes, 4)
steps = 0
while p < len(data) and steps < 400:
    steps += 1
    op = data[p]; p += 1
    code = op & 0x3f
    long = bool(op & 0x40)
    if code == 0x01:
        n = data[p]; p += 1
        if long: n = struct.unpack_from('<h', data, p)[1] if False else struct.unpack_from('<h', data, p)[0]; p += 2
        x = 0; y += n
    elif code == 0x02:
        plane = data[p]; p += 1
        x = 0
    elif code == 0x03:
        n = data[p]; p += 1
        if long: n = struct.unpack_from('<h', data, p)[0]; p += 2
        x += n
    elif code == 0x05:
        n = data[p]; p += 1
        if long:
            n = struct.unpack_from('<h', data, p)[0]; p += 2
        count = n + 1
        offset = (rows - y - 1) * cols * planes + x * planes + plane
        if offset < 0 or offset + count * planes > pixel_info_length:
            print('FAIL at step', steps, 'y', y, 'x', x, 'plane', plane,
                  'count', count, 'offset', offset, 'limit', pixel_info_length, 'byte pos', p)
            break
        p += count
        if count & 1: p += 1
        x += count
    elif code == 0x06:
        n = data[p]; p += 1
        if long:
            n = struct.unpack_from('<h', data, p)[0]; p += 2
        count = n + 1
        p += 1
        x += count
    elif code == 0x07:
        print('EOF at step', steps, 'y', y, 'p', p, 'of', len(data))
        break
    else:
        print('unknown opcode', hex(code), 'at', p-1); break
else:
    print('ran out, steps', steps, 'p', p)
