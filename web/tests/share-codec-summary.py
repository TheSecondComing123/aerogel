"""Strict diagnostic summaries; no inferred layers, requested-frame-rate measurements, or fixture data."""
import collections
import json
import pathlib
import statistics
import sys

from importlib import import_module
motion = import_module('share-motion-summary')


def intervals(rows, codec, widths):
    result = []
    for a, b in zip(rows, rows[1:]):
        old, new = a.get('sent'), b.get('sent')
        if not old or not new:
            continue
        dt = (new['time'] - old['time']) / 1000
        if not .75 <= dt <= 2.5:
            continue
        layers = {}
        for width in widths:
            matches = [s for s in new['stats'] if s.get('type') == 'outbound-rtp'
                       and s.get('frameWidth') == width and s.get('frameHeight') == width * 9 // 16
                       and s.get('codec', '').lower() == 'video/' + codec]
            if len(matches) != 1:
                break
            n = matches[0]
            o = next((s for s in old['stats'] if s['id'] == n['id']
                      and s.get('frameWidth') == width and s.get('frameHeight') == n['frameHeight']
                      and s.get('codec', '').lower() == 'video/' + codec), None)
            if not o:
                break
            fields = ['framesEncoded','framesSent','bytesSent','totalEncodeTime']
            if not all(isinstance(s.get(k), (float, int)) for s in [o,n] for k in fields):
                break
            enc, sent, size, et = (n[k] - o[k] for k in fields)
            seconds = (n['timestamp'] - o['timestamp']) / 1000
            if min(enc, sent, size) <= 0 or et < 0 or not .75 <= seconds <= 2.5:
                break
            layers[width] = {'encoded_fps':enc / seconds, 'sent_fps':sent / seconds,
                             'mbps':size * 8 / seconds / 1e6, 'encode_ms_per_frame':1000 * et / enc,
                             'encoder':n.get('encoderImplementation'), 'power_efficient':n.get('powerEfficientEncoder'),
                             'limitation':n.get('qualityLimitationReason'),
                             'target_mbps':n.get('targetBitrate', 0) / 1e6, 'encode_seconds_per_second':et / seconds}
        if len(layers) != len(widths):
            continue
        # Reject any additional comparably active video encoding, even if negotiation says one.
        active = []
        for n in new['stats']:
            if n.get('type') != 'outbound-rtp':
                continue
            o = next((s for s in old['stats'] if s['id'] == n['id']), {})
            if n.get('framesEncoded', 0) > o.get('framesEncoded', 0) and n.get('framesSent', 0) > o.get('framesSent', 0):
                active.append(n)
        if len(active) != len(widths):
            continue
        # Receiver must actually decode requested codec, not fallback. Res/full frame gate is below.
        if not all(v and any(s.get('type') == 'inbound-rtp' and s.get('framesDecoded', 0) > 0
                   and s.get('codec', '').lower() == 'video/' + codec for s in v['stats']) for v in b['received']):
            continue
        result.append({'source_requested_fps':(new['produced'] - old['produced']) / dt,
                       'bwe_mbps':new.get('bwe', {}).get('availableOutgoingBitrate', 0) / 1e6,
                       'layers':layers})
    return result


def summary(path):
    case = path.stem
    _, codec, topology, workload = case.split('-')
    rows = [json.loads(line) for line in path.read_text().splitlines() if line.startswith('{')]
    exit_path = path.with_suffix('.exit')
    succeeded = exit_path.exists() and exit_path.read_text().strip() == '0'
    encrypted = any(r.get('diagnosticEncryption') == 'GCM' for r in rows)
    steady = [r for r in rows if r.get('phase') == 'control' and r.get('second', -1) >= 5 and 'sent' in r]
    widths = [2560,1280,640] if topology == 'triple' else [2560]
    matched = intervals(steady, codec, widths)
    def med(values): return round(statistics.median(values), 3) if values else None
    rates = {}
    for width in widths:
        selected = [r['layers'][width] for r in matched]
        rates[width] = {field:med([r[field] for r in selected]) for field in ('encoded_fps','sent_fps','mbps','encode_ms_per_frame','target_mbps','encode_seconds_per_second')}
        rates[width]['encoders'] = sorted(set(r['encoder'] for r in selected if r['encoder']))
        rates[width]['power_efficient'] = sorted(set(r['power_efficient'] for r in selected if r['power_efficient'] is not None))
        rates[width]['limitations'] = dict(collections.Counter(r['limitation'] for r in selected))
    receiver = motion.summarize(rows)
    n = len(steady) - 1
    source_fps = med([r['source_requested_fps'] for r in matched])
    # A triple-layer timing comparison is meaningful only when all layers actually ran together
    # throughout most steady samples. Full resolution is required in both viewers for most intervals.
    qualified = (succeeded and encrypted and n >= 8 and len(matched) >= max(8, n * .8)
                 and source_fps is not None and 55 <= source_fps <= 65
                 and receiver.get('steady') and all(v['full_res_intervals'] >= n * .8 for v in receiver['viewers']))
    return {'case':case, 'codec':codec, 'topology':topology, 'workload':workload, 'passed_process':succeeded,
            'gcm':encrypted, 'comparison_qualified':bool(qualified), 'matched_active_layer_intervals':len(matched),
            'steady_intervals':n, 'source_requested_fps':source_fps,
            'bwe_mbps':med([r['bwe_mbps'] for r in matched]), 'layer_stats':rates,
            'aggregate_encode_seconds_per_second':med([sum(layer['encode_seconds_per_second'] for layer in r['layers'].values()) for r in matched]),
            'receiver':receiver}


if __name__ == '__main__':
    root = pathlib.Path(sys.argv[1])
    for path in sorted(root.glob('[0-9]*-*-*-*.jsonl')):
        print(json.dumps(summary(path)))
