"""Generate a synthetic, H.264-compressed optical fixture with known delay."""
import subprocess
from analyze import MASK, encode

w,h = 640,112
output = 'synthetic-test.mp4'
cmd = ['ffmpeg','-y','-v','error','-f','rawvideo','-pix_fmt','gray',
       '-video_size',f'{w}x{h}','-framerate','60','-i','-','-c:v','libx264',
       '-crf','24','-pix_fmt','yuv420p',output]
with subprocess.Popen(cmd,stdin=subprocess.PIPE) as p:
    for frame in range(180):
        stamp = (MASK-600+round(frame*1000/60)) & MASK
        pixels = bytearray([115]*(w*h))
        for y0,value in [(12,stamp),(65,(stamp-150)&MASK)]:
            for i,b in enumerate(encode(value)):
                x0 = 20+i*20
                for y in range(y0,y0+32):
                    pixels[y*w+x0:y*w+x0+20] = bytes([235 if b else 15])*20
        if frame in (40,41,42):
            for y in range(65,97):
                pixels[y*w+20:y*w+40] = bytes([235])*20
        p.stdin.write(pixels)
    p.stdin.close()
    if p.wait():
        raise RuntimeError('ffmpeg failed')
print('Generated',output)
