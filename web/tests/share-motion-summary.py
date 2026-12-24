"""Summarize actual full-resolution receiver and synthetic generator cadence.
Do not convert requested FPS, RID, or decode of smaller frames into a 1440p60 pass.
"""
import json
import pathlib
import sys


def summarize(rows):
    rows = [r for r in rows if r.get('phase') and 'received' in r and r.get('second', -1) >= 5]
    if len(rows) < 2:
        return {'steady': False, 'reason': 'missing steady samples'}
    rates = []
    for viewer in (0, 1):
        decoded = presented = duration = 0
        valid = 0
        for a, b in zip(rows, rows[1:]):
            av, bv = a['received'][viewer], b['received'][viewer]
            if not av or not bv:
                continue
            ap, bp = av.get('presentation'), bv.get('presentation')
            if not ap or not bp or ap['generation'] != bp['generation']:
                continue
            # Count only stable full-resolution intervals using actual timestamps.
            if av.get('picture') != [2560, 1440] or bv.get('picture') != [2560, 1440]:
                continue
            if any(bp['counts'].get(k, 0) != ap['counts'].get(k, 0) for k in set(ap['counts']) | set(bp['counts']) if k != '2560x1440'):
                continue
            old = next((s for s in av['stats'] if s.get('type') == 'inbound-rtp' and s.get('frameWidth') == 2560 and s.get('frameHeight') == 1440), None)
            new = next((s for s in bv['stats'] if old and s.get('id') == old['id'] and s.get('frameWidth') == 2560 and s.get('frameHeight') == 1440), None)
            if not new:
                continue
            seconds = (bp['at'] - ap['at']) / 1000
            d = new.get('framesDecoded', 0) - old.get('framesDecoded', 0)
            p = bp['counts'].get('2560x1440', 0) - ap['counts'].get('2560x1440', 0)
            if 0.75 <= seconds <= 2.5 and d >= 0 and p >= 0:
                decoded += d
                presented += p
                duration += seconds
                valid += 1
        rates.append({'full_res_intervals': valid, 'duration_s': round(duration, 2),
                      'decoded_fps': round(decoded / duration, 2) if duration else None,
                      'presented_fps': round(presented / duration, 2) if duration else None})
    first, last = rows[0].get('sent'), rows[-1].get('sent')
    generated = (last['produced'] - first['produced']) / ((last['time'] - first['time']) / 1000) if first and last and last['time'] > first['time'] else None
    target = all(r['full_res_intervals'] == len(rows) - 1 and r['presented_fps'] is not None and r['presented_fps'] >= 55 and r['decoded_fps'] >= 55 for r in rates)
    return {'steady': True, 'generated_fps': round(generated, 2) if generated is not None else None, 'viewers': rates,
            'target_55fps_at_1440p_both': target, 'measured_intervals': len(rows) - 1}


if __name__ == '__main__':
    folder = pathlib.Path(sys.argv[1])
    for path in sorted(folder.glob('*.jsonl')):
        if path.stem in ('summary', 'fullmotion-canvas-probe'):
            continue
        rows = []
        for text in path.read_text().splitlines():
            try:
                record = json.loads(text)
                if isinstance(record, dict):
                    rows.append(record)
            except json.JSONDecodeError:
                pass
        print(json.dumps({'case': path.stem, **summarize(rows)}))
