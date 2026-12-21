
const fs = require('fs');
const out = 'D:\\ACDSee\\rustviewer\\tests\\samples';
const be16 = v => { const b = Buffer.alloc(2); b.writeUInt16BE(v); return b; };
const be32 = v => { const b = Buffer.alloc(4); b.writeUInt32BE(v >>> 0); return b; };

function packbits(buf){
  const o = [];
  let i = 0;
  while (i < buf.length) {
    let run = 1;
    while (i + run < buf.length && buf[i + run] === buf[i] && run < 128) run++;
    if (run > 2) { o.push(0x100 - (run - 1)); o.push(buf[i]); i += run; }
    else { o.push(run - 1); for (let k = 0; k < run; k++) o.push(buf[i + k]); i += run; }
  }
  return Buffer.from(o);
}

function psd(w, h, rle) {
  const hdr = Buffer.concat([
    Buffer.from('8BPS'), be16(1), Buffer.alloc(6), be16(3), be32(h), be32(w), be16(8), be16(3)
  ]);
  const cms = be32(0);
  const res = be32(0);
  const lay = be32(0);

  // planar RGB: R = x*40, G = y*60, B = 200
  const planes = [[], [], []];
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      planes[0].push((x * 40) & 255);
      planes[1].push((y * 60) & 255);
      planes[2].push(200);
    }

  if (!rle) {
    const body = Buffer.concat([be16(0), ...planes.map(p => Buffer.from(p))]);
    return Buffer.concat([hdr, cms, res, lay, body]);
  }

  const rows = planes.map(p => {
    const out = [];
    for (let y = 0; y < h; y++) out.push(packbits(Buffer.from(p.slice(y * w, (y + 1) * w))));
    return out;
  });
  const counts = [];
  rows.forEach(r => r.forEach(b => counts.push(be16(b.length))));
  const body = Buffer.concat([be16(1), ...counts, ...rows.flat()]);
  return Buffer.concat([hdr, cms, res, lay, body]);
}

fs.writeFileSync(out + '\\raw.psd', psd(3, 2, false));
fs.writeFileSync(out + '\\rle.psd', psd(3, 2, true));
console.log('raw', psd(3,2,false).length, 'rle', psd(3,2,true).length);
