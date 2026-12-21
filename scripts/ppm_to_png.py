"""Convert the verification harness's binary RGB PPM to PNG, using stdlib only."""
import struct,sys,zlib
from pathlib import Path

for argument in sys.argv[1:]:
    source=Path(argument)
    magic,dimensions,maximum,pixels=source.read_bytes().split(b'\n',3)
    width,height=map(int,dimensions.split())
    assert magic==b'P6' and maximum==b'255' and len(pixels)==width*height*3
    def chunk(kind,data):
        return struct.pack('>I',len(data))+kind+data+struct.pack('>I',zlib.crc32(kind+data)&0xffffffff)
    rows=b''.join(b'\0'+pixels[y*width*3:(y+1)*width*3] for y in range(height))
    png=b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',width,height,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(rows))+chunk(b'IEND',b'')
    source.with_suffix('.png').write_bytes(png)
