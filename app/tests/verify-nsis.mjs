// Validate the installer without executing or installing it.
// NSIS layout/CRC: https://github.com/NSIS-Dev/nsis/blob/master/Source/build.cpp
import assert from 'node:assert/strict';
import { open, stat } from 'node:fs/promises';
import { createReadStream } from 'node:fs';
const path=process.argv[2];
if(!path)throw Error('Indica el instalador NSIS');
const info=await stat(path), file=await open(path,'r');
const head=Buffer.alloc(Math.min(info.size,1048576));
await file.read(head,0,head.length,0);
assert.equal(head.toString('ascii',0,2),'MZ');
const signature=Buffer.from('efbeadde4e756c6c736f6674496e7374','hex');
const offset=head.indexOf(signature)-4;
assert(offset>=512,'Falta la cabecera NSIS');
const flags=head.readUInt32LE(offset),length=head.readUInt32LE(offset+24);
assert.equal(flags & 4,0,'El instalador no contiene CRC');
const end=offset+length;
assert(end<=info.size && end>offset+28,'Longitud incompleta');
const trailer=Buffer.alloc(4);await file.read(trailer,0,4,end-4);await file.close();
const table=new Uint32Array(256);
for(let n=0;n<256;n++){let value=n;for(let bit=0;bit<8;bit++)value=(value&1)?0xedb88320^(value>>>1):value>>>1;table[n]=value>>>0;}
let crc=0xffffffff;
for await(const chunk of createReadStream(path,{start:512,end:end-5,highWaterMark:1048576}))for(const byte of chunk)crc=table[(crc^byte)&255]^(crc>>>8);
crc=(crc^0xffffffff)>>>0;
assert.equal(crc,trailer.readUInt32LE(0),'El CRC del instalador no coincide');
console.log(JSON.stringify({installer:path,size:info.size,headerOffset:offset,dataEnd:end,crc32:crc.toString(16).padStart(8,'0'),integrity:'ok'}));
