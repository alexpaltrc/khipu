// Draws every icon file from the geometry below, beside this script: node generate.mjs (needs sharp).
// design/store/icon-300.png is the Store listing's own.
import fs from 'node:fs/promises';
import path from 'node:path';
import sharp from 'sharp';
const out=import.meta.dirname;
for(const d of ['tray','msix'])await fs.mkdir(path.join(out,d),{recursive:true});
const brand={violet:'#A99BE7',ink:'#211B37'};
const tray={dark:{active:'#F3F4F7',paused:'#9497A1'},light:{active:'#22252C',paused:'#747781'}};
const body='M7 24 C6 18 12 19 12 14 C12 7 20 6 26 9 C30 11 28 20 25 23 C25 28 18 31 13 29 C11 33 7 32 8 27 C3 25 4 20 7 24 Z';
function symbol(color=brand.ink,small=false){
 const eye=small?2.45:2.1,w=small?2.5:1.8,k=small?2.6:2.35;
 return `<g fill="${color}"><path fill-rule="evenodd" d="${body} M${22.1+eye} 14.1 a${eye} ${eye} 0 1 0 ${-2*eye} 0 a${eye} ${eye} 0 1 0 ${2*eye} 0 Z"/><path d="M26 17 L33 18 L26 21 Z"/><path d="M4 32 C12 35 25 31 35 32 M17 29 L17 33" fill="none" stroke="${color}" stroke-width="${w}" stroke-linecap="round"/><circle cx="10.85" cy="33.95" r="${k}"/><circle cx="29.35" cy="31.85" r="${k}"/></g>`;
}
function svg(content,view='0 0 40 40',width=40,height=40){return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="${view}">${content}</svg>`;}
function appSvg(n=256,full=false){return svg(`<rect width="40" height="40" rx="${full?0:8.8}" fill="${brand.violet}"/><g transform="translate(3.95 3.49) scale(.83)">${symbol(brand.ink,n<=24)}</g>`);}
async function png(s,file,w,h=w){await sharp(Buffer.from(s)).resize(w,h).png().toFile(path.join(out,file));}
await fs.writeFile(path.join(out,'symbol.svg'),svg(symbol()));
await fs.writeFile(path.join(out,'app.svg'),appSvg());
await fs.writeFile(path.join(out,'symbol-small.svg'),svg(symbol(brand.ink,true)));

const icoPNGs=[];
for(const n of [16,20,24,32,40,48,64,128,256])icoPNGs.push({n,data:await sharp(Buffer.from(appSvg(n))).resize(n,n).png().toBuffer()});
function ico(images){let offset=6+16*images.length;const header=Buffer.alloc(offset);header.writeUInt16LE(1,2);header.writeUInt16LE(images.length,4);images.forEach(({n,data},i)=>{const at=6+i*16;header[at]=n===256?0:n;header[at+1]=header[at];header.writeUInt16LE(1,at+4);header.writeUInt16LE(32,at+6);header.writeUInt32LE(data.length,at+8);header.writeUInt32LE(offset,at+12);offset+=data.length;});return Buffer.concat([header,...images.map(x=>x.data)]);}
await fs.writeFile(path.join(out,'khipu.ico'),ico(icoPNGs));
await png(appSvg(),'khipu-256.png',256);

for(const theme of ['light','dark'])for(const state of ['active','paused'])for(const n of [16,20,24,32,40,48,64])await png(svg(symbol(tray[theme][state],n<=24)),`tray/khipu-${theme}-${state}-${n}.png`,n);
for(const [name,baseW,baseH] of [['Square44x44Logo',44,44],['Square150x150Logo',150,150],['Wide310x150Logo',310,150],['StoreLogo',50,50]])for(const scale of [100,125,150,200,400]){
 const w=Math.floor(baseW*scale/100+.5),h=Math.floor(baseH*scale/100+.5);
 let source=appSvg(w);
 if(baseH===150){const unit=100;const x=(baseW-unit)/2,y=(baseH-unit)/2;source=svg(`<rect width="${baseW}" height="${baseH}" fill="${brand.violet}"/><g transform="translate(${x} ${y}) scale(${unit/40})">${symbol()}</g>`,`0 0 ${baseW} ${baseH}`,baseW,baseH);}
 await png(source,`msix/${name}.scale-${scale}.png`,w,h);
}
for(const n of [16,20,24,30,32,36,40,48,60,64,72,80,96,256])for(const suffix of ['','_altform-unplated','_altform-lightunplated'])await png(appSvg(n),`msix/Square44x44Logo.targetsize-${n}${suffix}.png`,n);
