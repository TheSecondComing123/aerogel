#!/usr/bin/env python3
"""Decode two copies of a 30-cell optical timestamp filmed in the same clip."""
import argparse
import csv
import json
import math
import statistics
import subprocess
import sys

MASK = (1 << 20) - 1
ANCHORS = {0: 0, 1: 1, 2: 0, 3: 1, 28: 1, 29: 0}

def crc(value):
    rem = value << 4
    for bit in range(23, 3, -1):
        if rem & (1 << bit):
            rem ^= 0b10011 << (bit - 4)
    return rem & 15

def encode(value):
    payload = (value << 4) | crc(value)
    return [0, 1, 0, 1] + [(payload >> b) & 1 for b in range(23, -1, -1)] + [1, 0]

def decode(levels, min_contrast=40):
    dark = statistics.median(levels[i] for i in (0, 2, 29))
    light = statistics.median(levels[i] for i in (1, 3, 28))
    if light - dark < min_contrast:
        return None
    bits = [int(level > (dark + light) / 2) for level in levels]
    if any(bits[i] != bit for i, bit in ANCHORS.items()):
        return None
    payload = 0
    for bit in bits[4:28]:
        payload = (payload << 1) | bit
    stamp = payload >> 4
    return stamp if crc(stamp) == payload & 15 else None

def delay(source, receiver):
    return ((source - receiver + (1 << 19)) & MASK) - (1 << 19)

def sample(frame, width, height, line, radius):
    x0, y0, x1, y1 = line
    levels = []
    for i in range(30):
        x = round(x0 + (x1 - x0) * i / 29)
        y = round(y0 + (y1 - y0) * i / 29)
        patch = [frame[row * width + col]
                 for row in range(max(0,y-radius), min(height,y+radius+1))
                 for col in range(max(0,x-radius), min(width,x+radius+1))]
        if not patch:
            return None
        levels.append(statistics.median(patch))
    return decode(levels)

def percentile(values, p):
    return values[max(0, math.ceil(len(values) * p) - 1)]

def run(args):
    stream = json.loads(subprocess.check_output([
        'ffprobe','-v','error','-select_streams','v:0','-show_entries',
        'stream=width,height','-of','json',args.video
    ]))['streams'][0]
    w, h = stream['width'], stream['height']
    for line in (args.source, args.receiver):
        x0,y0,x1,y1 = line
        if not (0 <= x0 < w and 0 <= x1 < w and 0 <= y0 < h and 0 <= y1 < h):
            raise SystemExit("Marker coordinates outside video. Use first and last cell centers.")
        if math.hypot(x1-x0,y1-y0)/29 < 2*args.radius+1:
            raise SystemExit("Bars too narrow for sample radius; reduce radius or film closer.")
    command = ['ffmpeg','-v','error','-noautorotate','-i',args.video,'-map','0:v:0',
               '-an','-sn','-dn','-vf','format=gray','-fps_mode','passthrough',
               '-f','rawvideo','-pix_fmt','gray','pipe:1']
    count, one, two, changed = 0,0,0,0
    previous = None
    results = []
    with subprocess.Popen(command, stdout=subprocess.PIPE) as process, open(args.csv,'w',newline='') as out:
        writer = csv.writer(out)
        writer.writerow(['camera_frame','source_ms','receiver_ms','delay_ms'])
        while frame := process.stdout.read(w*h):
            if len(frame) != w*h:
                raise RuntimeError("Incomplete raw video frame")
            count += 1
            source = sample(frame,w,h,args.source,args.radius)
            receiver = sample(frame,w,h,args.receiver,args.radius)
            one += source is not None or receiver is not None
            if source is None or receiver is None:
                writer.writerow([count,source,receiver,None])
                continue
            d = delay(source,receiver)
            writer.writerow([count,source,receiver,d])
            results.append(d)
            two += 1
            changed += previous is None or receiver != previous
            previous = receiver
        if process.wait():
            raise RuntimeError("ffmpeg could not decode video")
    print(f"Camera frames: {count}; both decoded: {two} ({100*two/max(1,count):.1f}%); at least one: {one}")
    if not results:
        raise SystemExit("No dual-marker frames decoded. Film closer / check sample endpoints.")
    values = sorted(results)
    print(f"Delay ms: min {values[0]}, median {statistics.median(values):.1f}, p95 {percentile(values,.95)}, max {values[-1]}")
    print(f"Unique observed receiver updates (consecutive transitions): {changed}")
    print(f"Negative delay samples: {sum(d < 0 for d in values)} (inspect camera/marker alignment)")
    print(f"Per-frame results: {args.csv}")
    if two / max(1,count) < .75:
        print("WARNING: low decoding coverage; do not treat summary as a reliable measurement.",file=sys.stderr)
        return 2
    return 0

def line(value):
    try:
        coords = tuple(map(int,value.split(',')))
        if len(coords) == 4:
            return coords
    except ValueError:
        pass
    raise argparse.ArgumentTypeError('expected x0,y0,x1,y1')

def self_test():
    for n in [0,1,15,12345,MASK-1,MASK]:
        levels = [15+220*bit for bit in encode(n)]
        assert decode(levels)==n
        for i in range(4,28):
            corrupt = levels.copy()
            corrupt[i] = 250-corrupt[i]
            # Flip from 15 to 235 or vice versa.
            assert decode(corrupt) is None
    assert decode([70]*30) is None
    assert delay(50, MASK-99) == 150
    assert delay(100,250) == -150
    print('Self-test passed: all anchors/CRC, single-bit errors, contrast and timestamp wrap.')

if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('video',nargs='?')
    p.add_argument('--source',type=line,help='first and last source bar centers: x0,y0,x1,y1')
    p.add_argument('--receiver',type=line,help='first and last receiver bar centers: x0,y0,x1,y1')
    p.add_argument('--radius',type=int,default=2)
    p.add_argument('--csv',default='timing.csv')
    p.add_argument('--self-test',action='store_true')
    args=p.parse_args()
    if args.self_test:
        self_test()
    else:
        if not (args.video and args.source and args.receiver) or args.radius < 0:
            p.error('provide video, both marker lines and nonnegative radius')
        sys.exit(run(args))
