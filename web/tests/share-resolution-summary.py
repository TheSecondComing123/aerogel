"""Separate measured 1080/1440 quality from requested capture or negotiated layers."""
import json
import csv
import math
import re
import pathlib
import statistics
import sys
import tempfile

CODEC = 'video/h264'

def med(values):
    return round(statistics.median(values), 3) if values else None

def rate_interval(a, b, size):
    ap, bp = a.get('presentation'), b.get('presentation')
    if (a.get('picture') != size or b.get('picture') != size or not ap or not bp
            or ap['generation'] != bp['generation'] or bp['mediaTime'] <= ap['mediaTime']):
        return None
    key = 'x'.join(map(str,size))
    if any(bp['counts'].get(k,0) != ap['counts'].get(k,0) for k in set(ap['counts']) | set(bp['counts']) if k != key):
        return None
    old = [s for s in a['stats'] if s.get('type') == 'inbound-rtp' and s.get('codec','').lower() == CODEC
           and [s.get('frameWidth'),s.get('frameHeight')] == size]
    if len(old) != 1:
        return None
    old = old[0]
    new = next((s for s in b['stats'] if s['id'] == old['id'] and s.get('type') == 'inbound-rtp'
                and s.get('codec','').lower() == CODEC and [s.get('frameWidth'),s.get('frameHeight')] == size),None)
    if not new:
        return None
    p = bp['counts'].get(key,0)-ap['counts'].get(key,0)
    d = new.get('framesDecoded',-1)-old.get('framesDecoded',0)
    ds = (new['timestamp']-old['timestamp'])/1000
    ps = (bp['at']-ap['at'])/1000
    # Independent RTP and presentation clocks; the two observation windows must overlap.
    overlap = min(new['timestamp'],bp['at'])-max(old['timestamp'],ap['at'])
    if min(p,d) < 0 or not (.75 <= ds <= 2.5 and .75 <= ps <= 2.5 and overlap >= 750):
        return None
    return (p,d,ps,ds)

def interval_percentile(values, percentile):
    if not values: return None
    return round(sorted(values)[math.ceil(percentile*len(values))-1],3)

def evaluate(rows, size, process_ok, isolation_ok=False):
    # Do not accept fixture records as real calls, even though fixtures have synthetic RTC rows.
    negotiated = next((r for r in rows if r.get('mode') == 'livekit' and r.get('requestedSize') == size
                       and r.get('requestedFps') == 60 and r.get('diagnosticCodec') == 'h264'),None)
    encrypted = any(r.get('diagnosticEncryption') == 'GCM' for r in rows)
    ceilings = [9_000_000 if size[1] == 1080 else 16_000_000, 1_500_000, 200_000]
    params = next((r.get('negotiatedEncodings') for r in rows if 'negotiatedEncodings' in r),None)
    valid_params = bool(params and len(params)==3 and
        [p.get('scaleResolutionDownBy') for p in params]==([1,1.5,3] if size[1]==1080 else [1,2,4]) and
        [p.get('maxBitrate') for p in params]==ceilings and [p.get('maxFramerate') for p in params]==[60,30,15])
    steady = [r for r in rows if r.get('phase') == 'control' and r.get('second',-1)>=5 and r.get('sent') and len(r.get('received',[]))==2]
    n = max(0,len(steady)-1)
    both_valid = []
    metrics = [[],[]]
    source = []
    targets = []
    bwe = []
    top_sent = []
    top_encoded = []
    top_mbps = []
    low_active = {640:0,1280:0}
    limitations = []
    for a,b in zip(steady,steady[1:]):
        old,new = a['sent'],b['sent']
        if old.get('capture',[])[:2] != size or new.get('capture',[])[:2] != size:
            continue
        dt=(new['time']-old['time'])/1000
        if not .75 <= dt <= 2.5:
            continue
        source.append((new['produced']-old['produced'])/dt)
        # Sender must remain actual full-size H264, independent of negotiated configuration.
        high=[s for s in new['stats'] if s.get('type')=='outbound-rtp' and s.get('codec','').lower()==CODEC
              and [s.get('frameWidth'),s.get('frameHeight')]==size]
        if len(high)!=1:
            continue
        high=high[0]
        prior=next((s for s in old['stats'] if s['id']==high['id'] and s.get('type')=='outbound-rtp'
                    and s.get('codec','').lower()==CODEC and [s.get('frameWidth'),s.get('frameHeight')]==size),None)
        if not prior:
            continue
        dts=(high['timestamp']-prior['timestamp'])/1000
        vals=[high.get(k,-1)-prior.get(k,0) for k in ('framesEncoded','framesSent','bytesSent')]
        if min(vals)<=0 or not .75 <= dts <= 2.5:
            continue
        top_encoded.append(vals[0]/dts); top_sent.append(vals[1]/dts); top_mbps.append(vals[2]*8/dts/1e6)
        if high.get('targetBitrate') is not None: targets.append(high['targetBitrate']/1e6)
        if new.get('bwe',{}).get('availableOutgoingBitrate') is not None: bwe.append(new['bwe']['availableOutgoingBitrate']/1e6)
        if high.get('qualityLimitationReason') is not None: limitations.append(high['qualityLimitationReason'])
        for width in low_active:
            for s in new['stats']:
                if s.get('type')=='outbound-rtp' and s.get('codec','').lower()==CODEC and s.get('frameWidth')==width:
                    p=next((o for o in old['stats'] if o['id']==s['id'] and o.get('frameWidth')==width),None)
                    if p and s.get('framesSent',0)>p.get('framesSent',0):
                        low_active[width]+=1
                        break
        matched = [rate_interval(a['received'][i],b['received'][i],size) if a['received'][i] and b['received'][i] else None for i in (0,1)]
        if all(matched):
            both_valid.append(True)
            for i,m in enumerate(matched): metrics[i].append(m)
    viewers = []
    for m in metrics:
        presented, decoded, ps, ds = map(sum,zip(*m)) if m else (0,0,0,0)
        viewers.append({'presented_fps':round(presented/ps,3) if ps else None,
                       'decoded_fps':round(decoded/ds,3) if ds else None,
                       'lowest_interval_presented_fps':round(min(p/t for p,d,t,ds in m),3) if m else None,
                       'p05_interval_presented_fps':interval_percentile([p/t for p,d,t,ds in m],.05),
                       'p95_interval_presented_fps':interval_percentile([p/t for p,d,t,ds in m],.95),
                       'lowest_interval_decoded_fps':round(min(d/ds for p,d,t,ds in m),3) if m else None,
                       'p05_interval_decoded_fps':interval_percentile([d/ds for p,d,t,ds in m],.05),
                       'p95_interval_decoded_fps':interval_percentile([d/ds for p,d,t,ds in m],.95),
                       'matched_seconds':round(ps,2)})
    source_fps=med(source)
    qualified=bool(process_ok and isolation_ok and negotiated and encrypted and valid_params and n>=8 and len(source)==n and
                   source_fps is not None and 55<=source_fps<=65 and len(both_valid)>=max(8,.8*n))
    # 55 fps is an aggregate post-warmup target, not an every-window floor.
    # Missing/wrong-sized intervals invalidate it, even if retained intervals average high.
    target=bool(qualified and len(both_valid)==n and all(v['presented_fps']>=55 and v['decoded_fps']>=55 for v in viewers))
    return {'requested_size':size,'process_ok':process_ok,'fresh_sfu_proven':isolation_ok,'gcm':encrypted,'exact_ladder':valid_params,
            'comparison_qualified':qualified,'target_55fps_delivered_both':target,'steady_intervals':n,
            'concurrent_full_size_intervals':len(both_valid),'source_requested_fps':source_fps,'viewers':viewers,
            'top_encoded_fps_median':med(top_encoded),'top_sent_fps_median':med(top_sent),
            'top_rtp_mbps_median':med(top_mbps),'top_target_mbps_median':med(targets),
            'sender_bwe_mbps_median':med(bwe),'lower_layer_active_intervals':low_active,
            'quality_limitations':{k:limitations.count(k) for k in set(limitations)}}

def self_test():
    # Synthetic counters are only regression fixtures for the gate, not benchmark observations.
    size=[1920,1080]
    def records():
        rows=[{'mode':'livekit','requestedSize':size,'requestedFps':60,'diagnosticCodec':'h264'},
              {'diagnosticEncryption':'GCM'},
              {'negotiatedEncodings':[{'scaleResolutionDownBy':s,'maxBitrate':b,'maxFramerate':f}
                 for s,b,f in zip([1,1.5,3],[9000000,1500000,200000],[60,30,15])]}]
        for i in range(5,16):
            def r(v):
                return {'picture':size,'presentation':{'generation':1,'mediaTime':i,'counts':{'1920x1080':i*60},'at':i*1000},
                        'stats':[{'id':str(v),'type':'inbound-rtp','codec':CODEC,'frameWidth':1920,'frameHeight':1080,
                                  'framesDecoded':i*60,'timestamp':i*1000}]}
            rows.append({'phase':'control','second':i,'sent':{'capture':size+[0],'time':i*1000,'produced':i*60,
                        'stats':[{'id':'top','type':'outbound-rtp','codec':CODEC,'frameWidth':1920,'frameHeight':1080,
                                  'framesEncoded':i*60,'framesSent':i*60,'bytesSent':i*1000,'timestamp':i*1000}]},
                         'received':[r(0),r(1)]})
        return rows
    good=records()
    assert evaluate(good,size,True,True)['target_55fps_delivered_both']
    assert not evaluate(good,size,False,True)['target_55fps_delivered_both']
    assert not evaluate([r for r in good if 'diagnosticEncryption' not in r],size,True,True)['target_55fps_delivered_both']
    assert not evaluate(good,[2560,1440],True,True)['target_55fps_delivered_both']
    bad=records(); bad[-1]['received'][1]['presentation']['counts']['640x360']=1
    assert not evaluate(bad,size,True,True)['target_55fps_delivered_both']
    bad=records(); bad[0]['mode']='capture-probe-fixture'
    assert not evaluate(bad,size,True,True)['target_55fps_delivered_both']
    bad=records()
    for r in bad[3:]:
        for v in r['received']:
            v['presentation']['counts']['1920x1080']=r['second']*40
            v['stats'][0]['framesDecoded']=r['second']*40
    assert not evaluate(bad,size,True,True)['target_55fps_delivered_both']
    assert not evaluate(good,size,True,False)['target_55fps_delivered_both']
    assert interval_percentile(list(range(1,21)),.95)==19
    with tempfile.TemporaryDirectory() as folder:
        path=pathlib.Path(folder)/'1-1080-scroll.jsonl'
        path.with_suffix('.isolation').write_text('passed')
        def receipt(kind,value):
            path.with_name(path.stem+'-'+kind+'.log').write_text(value)
        path.with_name(path.stem+'-processes.csv').write_text('role,pid,starttime\nsfu,42,100\nweb,43,101\n')
        receipt('listeners-before','\n'); receipt('listeners-after','\n')
        listeners='\n'.join(f'{proto} LISTEN 0 128 127.0.0.1:{port} 0.0.0.0:* users:(("fixture",pid={pid},fd=5))'
                            for proto,port,pid in [('tcp',7994,42),('tcp',7995,42),('udp',7996,42),('tcp',7997,43)])
        receipt('listeners-ready',listeners); receipt('listeners-after-media',listeners)
        seen=set()
        assert isolation_proof(path,seen) and seen=={42,43}
        assert not isolation_proof(path,seen)  # repeated PID cannot qualify a second trial
        receipt('listeners-after','stale listener')
        assert not isolation_proof(path,set())
        receipt('listeners-after','')
        receipt('listeners-ready',listeners.replace('pid=42,','pid=99,',1))
        assert not isolation_proof(path,set())
        receipt('listeners-ready',listeners)
        path.with_suffix('.isolation').unlink()
        assert not isolation_proof(path,set())
    print('motion resolution summary: 14 regression checks passed (synthetic counters/listener receipts only)')

def isolation_proof(path, seen):
    """A success marker alone is insufficient; inspect the recorded process/listener receipts."""
    try:
        if path.with_suffix('.isolation').read_text().strip()!='passed':
            return False
        def receipt(kind):
            return path.with_name(path.stem+'-'+kind+'.log').read_text().strip()
        if receipt('listeners-before') or receipt('listeners-after'):
            return False
        with path.with_name(path.stem+'-processes.csv').open() as stream:
            records=list(csv.DictReader(stream))
        if len(records)!=2 or {p['role'] for p in records}!={'sfu','web'}:
            return False
        identities={p['role']: (int(p['pid']),int(p['starttime'])) for p in records}
        if len({p[0] for p in identities.values()})!=2 or any(p[0]<=0 or p[1]<=0 or p[0] in seen for p in identities.values()):
            return False
        owners={('tcp','7994'):identities['sfu'][0],('tcp','7995'):identities['sfu'][0],
                ('udp','7996'):identities['sfu'][0],('tcp','7997'):identities['web'][0]}
        for phase in ('listeners-ready','listeners-after-media'):
            found=set()
            for line in receipt(phase).splitlines():
                columns=line.split(maxsplit=6)
                if len(columns)<7: return False
                entry=(columns[0],columns[4].rsplit(':',1)[-1])
                if entry not in owners or set(map(int,re.findall(r'pid=(\d+),',line)))!={owners[entry]}:
                    return False
                found.add(entry)
            if found!=set(owners): return False
        seen.update(p[0] for p in identities.values())
        return True
    except (OSError,ValueError,KeyError):
        return False

def run(folder):
    results=[]
    seen=set()
    for path in sorted(folder.glob('[0-9]*-*-*.jsonl')):
        rep,height,workload=path.stem.split('-')
        height=int(height); assert height in (1080,1440)
        rows=[json.loads(line) for line in path.read_text().splitlines() if line.startswith('{')]
        rc=path.with_suffix('.exit')
        result=evaluate(rows,[height*16//9,height],rc.exists() and rc.read_text().strip()=='0',isolation_proof(path,seen))
        results.append({'case':path.stem,'rep':int(rep),'workload':workload,'height':height,**result})
    return results

if __name__=='__main__':
    if sys.argv[1]=='--self-test':
        self_test()
    else:
        rows=run(pathlib.Path(sys.argv[1]))
        if len(sys.argv)>2 and sys.argv[2]=='--require-1080':
            reps=int(sys.argv[3])
            required={(i,w) for i in range(1,reps+1) for w in ('scroll','fullmotion')}
            successful={(r['rep'],r['workload']) for r in rows if r['height']==1080 and r['target_55fps_delivered_both']}
            if required!=successful:
                print('1080p60 target not demonstrated in every planned run:', sorted(required-successful),file=sys.stderr)
                sys.exit(1)
        else:
            for r in rows: print(json.dumps(r))
            for rep, workload in sorted({(r['rep'],r['workload']) for r in rows}):
                old=next((r for r in rows if r['rep']==rep and r['workload']==workload and r['height']==1440),None)
                new=next((r for r in rows if r['rep']==rep and r['workload']==workload and r['height']==1080),None)
                cadence_match=bool(old and new and old['source_requested_fps'] and new['source_requested_fps'] and
                                   abs(old['source_requested_fps']-new['source_requested_fps']) <= .05*old['source_requested_fps'])
                qualified=bool(cadence_match and old['comparison_qualified'] and new['comparison_qualified'])
                print(json.dumps({'paired_comparison':True,'rep':rep,'workload':workload,'source_cadence_matches_5pct':cadence_match,
                                  'qualified':qualified,'presented_fps_delta_1080_minus_1440':
                                  [round(new['viewers'][i]['presented_fps']-old['viewers'][i]['presented_fps'],3)
                                   for i in (0,1)] if qualified else None}))
