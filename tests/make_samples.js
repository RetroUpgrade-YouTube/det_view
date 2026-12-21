
const fs = require('fs');
const out = 'D:\\ACDSee\\rustviewer\\tests\\samples';
fs.mkdirSync(out, { recursive: true });

function le16(v){ const b=Buffer.alloc(2); b.writeUInt16LE(v); return b; }
function le32(v){ const b=Buffer.alloc(4); b.writeUInt32LE(v); return b; }

// RLE-encode a byte stream the PCX way
function pcxRle(buf){
  const out=[];
  let i=0;
  while(i<buf.length){
    let run=1;
    while(i+run<buf.length && buf[i+run]===buf[i] && run<63) run++;
    if(run>1){ out.push(0xC0|run, buf[i]); i+=run; }
    else { out.push(buf[i]); i++; }
  }
  return Buffer.from(out);
}

function pcx24(w,h){
  const bpl = w; // bytes per line per plane, even width
  const planeBytes = [];
  for(let y=0;y<h;y++){
    const r=[],g=[],b=[];
    for(let x=0;x<w;x++){ r.push(x*40&255); g.push(y*60&255); b.push(200); }
    planeBytes.push(Buffer.from(r),Buffer.from(g),Buffer.from(b));
  }
  const body = pcxRle(Buffer.concat(planeBytes));
  const hdr = Buffer.alloc(128);
  hdr[0]=0x0A; hdr[1]=5; hdr[2]=1; hdr[3]=8;
  le16(0).copy(hdr,4); le16(0).copy(hdr,6);
  le16(w-1).copy(hdr,8); le16(h-1).copy(hdr,10);
  le16(72).copy(hdr,12); le16(72).copy(hdr,14);
  hdr[65]=3;
  le16(bpl).copy(hdr,66);
  return Buffer.concat([hdr, body]);
}

function dib24(w,h){
  const rowBytes = Math.floor((24*w+31)/32)*4;
  const hdr = Buffer.alloc(40);
  le32(40).copy(hdr,0);
  const wb=Buffer.alloc(4); wb.writeInt32LE(w); wb.copy(hdr,4);
  const hb=Buffer.alloc(4); hb.writeInt32LE(h); hb.copy(hdr,8);
  le16(1).copy(hdr,12); le16(24).copy(hdr,14);
  le32(0).copy(hdr,16);
  le32(rowBytes*h).copy(hdr,20);
  const px=Buffer.alloc(rowBytes*h);
  for(let y=0;y<h;y++){
    const srcY = h-1-y; // bottom-up storage
    for(let x=0;x<w;x++){
      const o=y*rowBytes+x*3;
      px[o+0]=200; px[o+1]=srcY*60&255; px[o+2]=x*40&255;
    }
  }
  return Buffer.concat([hdr,px]);
}

function dcx(page){
  const offs=Buffer.alloc(1024);
  le32(4+1024).copy(offs,0);
  return Buffer.concat([le32(0x3ADE68B1), offs, page]);
}

const p24 = pcx24(4,2);
fs.writeFileSync(out+'\\rgb24.pcx', p24);
fs.writeFileSync(out+'\\rgb24.dib', dib24(4,2));
fs.writeFileSync(out+'\\multi.dcx', dcx(p24));
console.log('pcx', p24.length, 'dib', dib24(4,2).length, 'dcx', dcx(p24).length);
