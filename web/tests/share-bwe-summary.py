#!/usr/bin/env python3
"""Separate measured receiver startup, layer arrival, freeze and allocator evidence. No proxy speed claims."""
import csv
import json
import sys
from pathlib import Path


FULL = [2560, 1440]


def inbound(picture):
    return {s['id']: s for s in (picture or {}).get('stats', []) if s.get('type') == 'inbound-rtp'}


def receiver_samples(rows, phase, viewer):
    return [x['received'][viewer] for x in rows if x.get('phase') == phase and 'received' in x]


def deltas(samples):
    totals = {k: 0.0 for k in ('framesDecoded', 'freezeCount', 'totalFreezesDuration', 'packetsLost', 'nackCount', 'pliCount')}
    valid = resets = 0
    observed = {k: 0 for k in totals}
    for before, after in zip(samples, samples[1:]):
        a, b = inbound(before), inbound(after)
        shared = a.keys() & b.keys()
        if not shared:
            resets += 1
            continue
        valid += 1
        for ident in shared:
            for key in totals:
                if key not in a[ident] or key not in b[ident]:
                    continue
                delta = b[ident][key] - a[ident][key]
                # packetsLost can decrease if late packets arrive, but freeze/decoder counters cannot.
                if key == 'packetsLost' or delta >= 0:
                    totals[key] += delta
                    observed[key] += 1
    return {'comparableIntervals': valid, 'missingOrResetIntervals': resets, 'observedCounterIntervals': observed,
            **{key: value if observed[key] else None for key, value in totals.items()}}


def full_observed(samples, recovery_start):
    """Upper-bound sampling time for first *advancing decoded and presented* full-size video after cap removal."""
    if recovery_start is None:
        return None
    first = samples[0] if samples else None
    initially_full = bool(first and first.get('picture') == FULL and (first.get('presentation') or {}).get('counts', {}).get('2560x1440', 0))
    for a, b in zip(samples, samples[1:]):
        if not a or not b or b.get('picture') != FULL:
            continue
        ap, bp = a.get('presentation'), b.get('presentation')
        if not ap or not bp or ap.get('generation') != bp.get('generation'):
            continue
        advanced = bp.get('counts', {}).get('2560x1440', 0) - ap.get('counts', {}).get('2560x1440', 0)
        decoded = [after.get('framesDecoded', 0) - inbound(a)[ident].get('framesDecoded', 0)
                   for ident, after in inbound(b).items() if ident in inbound(a) and
                   [after.get('frameWidth'), after.get('frameHeight')] == FULL]
        if advanced > 0 and any(n > 0 for n in decoded):
            return {'alreadyFullAtFirstSample': initially_full, 'firstAdvancingFullObservedMs': round(bp['at'] - recovery_start, 1)}
    return {'alreadyFullAtFirstSample': initially_full, 'firstAdvancingFullObservedMs': None}


def summarize_case(path):
    rows = [json.loads(line) for line in path.read_text().splitlines() if line.strip()]
    startup = [{k: v for k, v in x.items() if k != 'last'} for x in rows if x.get('startup')]
    recovery_start = next((x['at'] for x in rows if x.get('phase') in ('recovery-start', 'recovery-no-first-picture')), None)
    gates = [{k: v for k, v in x.items() if k != 'intervals'} for x in rows if x.get('preflight') == 'overlapping-presented-resolution']
    rates = [x for x in rows if x.get('preflight') in ('rtp-observed', 'concurrent-rtp-and-resolution')]
    timings = {}
    for viewer in range(2):
        phases = {}
        for phase in ('control', 'shaped', 'recovery'):
            samples = receiver_samples(rows, phase, viewer)
            if not samples:
                continue
            last = samples[-1] or {}
            phases[phase] = {'sampleCount': len(samples), **deltas(samples), 'finalPicture': last.get('picture'),
                             'finalPresentationCounts': (last.get('presentation') or {}).get('counts')}
            if phase == 'recovery':
                phases[phase]['fullResolution'] = full_observed(samples, recovery_start)
        timings[str(viewer)] = phases
    status_file = path.with_suffix('.exit')
    enc = next((x for x in rows if x.get('negotiatedEncodings')), None)
    mode = next((x for x in rows if x.get('mode') == 'livekit'), None)
    return {'case': path.stem, 'exit': int(status_file.read_text()) if status_file.exists() else None, 'startup': startup,
            'mode': mode, 'encodings': enc, 'encodingFailure': any(x.get('encodingFailure') for x in rows),
            'gates': gates, 'rates': rates, 'viewers': timings}


def allocator_events(log, output):
    count = {'remote': 0, 'send': 0, 'probeResults': 0}
    with output.open('w') as out:
        for line in log.read_text().splitlines():
            cols = line.split('\t')
            if len(cols) < 5:
                continue
            message = cols[4]
            if 'remote bwe:' in message:
                count['remote'] += 1
            if 'using send side BWE' in message:
                count['send'] += 1
            if 'probe result' in message:
                count['probeResults'] += 1
            if not any(k in message.lower() for k in ('remote bwe:', 'send side bwe', 'stream allocator:', 'get next higher layer', 'setting subscriber track settings')):
                continue
            try:
                data = json.loads(line[line.index('{'):])
            except (ValueError, json.JSONDecodeError):
                continue
            event = {'at': cols[0], 'message': message}
            # Preserve relevant allocator evidence, not addresses/tokens/entire signaling contents.
            for key in ('room', 'participant', 'transport', 'trackID', 'channelCapacity', 'probeSignal', 'activeProbeClusterId', 'lastReceived',
                        'expectedBandwidthUsage', 'availableLayers', 'transition', 'bitrates', 'pacerBehavior', 'settings'):
                if key in data:
                    event[key] = data[key]
            if 'probeClusterInfo' in data:
                event['probeClusterInfo'] = {k: data['probeClusterInfo'].get(k) for k in ('Id', 'Goal', 'Result')}
            out.write(json.dumps(event) + '\n')
    return count


def summarize(root):
    results, setup_ok = [], True
    with (root / 'status.csv').open() as statuses:
        for status in csv.DictReader(statuses):
            repeat, mode = int(status['repeat']), status['mode']
            directory = root / f'r{repeat}-{mode}'
            log, config = directory / 'livekit.log', directory / 'livekit-config.yaml'
            counts = allocator_events(log, directory / 'allocator.jsonl') if log.exists() else {}
            config_ok = config.exists() and f'use_send_side_bwe: {str(mode == "send").lower()}' in config.read_text()
            observed = counts.get('send', 0) > 0 if mode == 'send' else counts.get('remote', 0) > 0 and not counts.get('send', 0)
            clean = (directory / 'cleanup-status.txt').read_text().strip() if (directory / 'cleanup-status.txt').exists() else 'missing'
            seed = (directory / 'netem-mode.txt').read_text().strip() if (directory / 'netem-mode.txt').exists() else 'missing'
            cases = [summarize_case(file) for file in sorted(directory.glob('*.jsonl')) if file.name.startswith(('control-', 'shaped-'))]
            valid = bool(config_ok and observed and clean == 'passed' and seed != 'missing' and len(cases) == 4 and
                         all(c['mode'] and c['mode'].get('profile') == 'progressive' and len(c['startup']) == 2 and c['encodings'] and not c['encodingFailure'] and c['exit'] is not None for c in cases))
            setup_ok &= valid
            results.append({'repeat': repeat, 'mode': mode, 'exit': int(status['status']), 'setupValid': valid, 'netemSeedMode': seed,
                            'cleanup': clean, 'configuredEstimator': config_ok, 'observedEstimator': observed, 'allocatorLogEvents': counts, 'cases': cases})
    for repeat in {r['repeat'] for r in results}:
        matched = [r for r in results if r['repeat'] == repeat]
        setup_ok &= len(matched) == 2 and {r['mode'] for r in matched} == {'remote', 'send'} and len({r['netemSeedMode'] for r in matched}) == 1
    return {'setupComparable': bool(results) and setup_ok, 'results': results}


def self_test():
    def sample(t, dimensions, n, freezes, duration):
        return {'picture': dimensions, 'presentation': {'generation': 1, 'at': t, 'counts': {'2560x1440': n if dimensions == FULL else 0}},
                'stats': [{'id': 'same', 'type': 'inbound-rtp', 'frameWidth': dimensions[0], 'frameHeight': dimensions[1], 'framesDecoded': n,
                           'freezeCount': freezes, 'totalFreezesDuration': duration, 'packetsLost': 3}]}
    rows = [sample(1000, [640, 360], 2, 1, 0.2), sample(2000, FULL, 10, 2, 0.5), sample(3000, FULL, 18, 2, 0.5)]
    assert full_observed(rows, 1000)['firstAdvancingFullObservedMs'] == 1000
    assert abs(deltas(rows)['totalFreezesDuration'] - 0.3) < 1e-9
    assert deltas(rows)['framesDecoded'] == 16
    assert full_observed([rows[0]], 1000)['firstAdvancingFullObservedMs'] is None
    assert deltas([rows[0], None, rows[2]])['missingOrResetIntervals'] == 2
    print('synthetic recovery/first-full/counter-reset fixture passed')


if __name__ == '__main__':
    if sys.argv[1:] == ['--self-test']:
        self_test()
    else:
        root = Path(sys.argv[1]); result = summarize(root)
        (root / 'bwe-comparison.json').write_text(json.dumps(result, indent=2))
        print(json.dumps(result))
        sys.exit(0 if result['setupComparable'] else 1)
