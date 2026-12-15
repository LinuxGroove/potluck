#!/usr/bin/env python3
"""Builds the trailer: python3 build.py [track] -> trailer/out/potluck-trailer.mp4"""
import subprocess, struct, math, os, sys, shutil
H = os.path.expanduser('~/potluck-trailer')
C = H + '/clips/1080p60/'
CARDS = H + '/trailer/cards/'
ST = H + '/trailer/stills/'
OUT = H + '/trailer/out'
FLAGS = [a for a in sys.argv[1:] if a.startswith('--')]
ARGS = [a for a in sys.argv[1:] if not a.startswith('--')]
SHORT = '--short' in FLAGS; VERT = '--vertical' in FLAGS
track = ARGS[0] if ARGS else 'track3'
MUSIC = ARGS[1] if len(ARGS) > 1 else H + f'/trailer/music/{track}.wav'
SUFFIX = ('-short' if SHORT else '') + ('-vertical' if VERT else '')
TMP = OUT + '/tmp' + SUFFIX; os.makedirs(TMP, exist_ok=True)
CP = 'v-' if VERT else ''
W, HT = (1080, 1920) if VERT else (1920, 1080)   # a loop file loops to the length

def run(*a):
    r = subprocess.run(a, capture_output=True, text=True)
    if r.returncode: print(' '.join(a)[:300], r.stderr[-600:]); sys.exit(1)

# ---- onset peaks of the music (50 per second) ----
raw = subprocess.run(['ffmpeg','-loglevel','error','-i',MUSIC,'-ac','1','-ar','11025','-f','s16le','-'],capture_output=True).stdout
n = len(raw)//2; x = struct.unpack('<%dh'%n, raw); hop = 220
e = [math.sqrt(sum(v*v for v in x[k*hop:(k+1)*hop])/hop) for k in range(n//hop)]
o = [max(0, e[k+1]-e[k]) for k in range(len(e)-1)]
sm = [sum(o[max(0,k-1):k+2])/3 for k in range(len(o))]
thr = sorted(sm)[int(len(sm)*0.75)]
LEN = float(subprocess.run(['ffprobe','-v','error','-show_entries','format=duration','-of','csv=p=0',MUSIC],capture_output=True,text=True).stdout)
peaks = [k/50 for k in range(2, len(sm)-2) if sm[k] > thr and sm[k] >= max(sm[k-2:k+3])]
peaks = [p + LEN * r for r in range(0, int(130 / LEN) + 2) for p in peaks]
def snap(t):
    near = [p for p in peaks if abs(p-t) < 0.3]
    return min(near, key=lambda p: abs(p-t)) if near else t

# ---- the plan: (section caption, [(source, in-point seconds, planned length)]) ----
P = [
 (None,       [('title', 0, 4.6)]),
 ('style',    [('52-players-closeup',2,2.5),('50-players-walk-run',2.5,2.3),('52-players-closeup',9,2.0),('50-players-walk-run',10.5,2.1),('50-players-walk-run',16,2.1)]),
 ('explore',  [('02-explore-blossom-grove',2,2.4),('03-explore-pine-snow',3,2.0),('07-explore-coast-reef',4,2.0),('04-explore-desert',5,2.0),('01-explore-meadow',5,2.0),('02-explore-blossom-grove',13,2.0),('09-weather-storm',5,1.8),('11-day-to-night-green',8,2.4),('10-weather-snow-winter',4,1.8)]),
 ('fly',      [('60-fly-phoenix',6,2.6),('61-fly-griffin',15.5,2.2),('60-fly-phoenix',15,2.0)]),
 ('build',    [('08-build-cottage',1,2.4),('08-build-cottage',7,2.0),('08-build-cottage',13,2.0),('08-build-cottage',19,2.6)]),
 ('craft',    [('64-craft-backpack-table',2.5,2.4),('64-craft-backpack-table',13,2.4),('64-craft-backpack-table',22,2.4)]),
 ('power',    [('14-contraption-lever-lamps',8,2.4),('40-power-generator-street',2,2.0),('40-power-generator-street',8,2.4),('40-power-generator-street',14,2.4)]),
 ('deep',     [('15-underground-vault-hall',3,2.2),('15-underground-vault-hall',11,1.8)]),
 ('warden',   [('41-boss-keepers',56.5,2.8),('41-boss-keepers',60,2.4)]),
 ('sovereign',[('41-boss-keepers',119,2.8),('41-boss-keepers',126,2.4)]),
 ('bellwright',[('41-boss-keepers',227,2.6),('41-boss-keepers',240,2.6)]),
 ('make',     [('19-creator-inside-the-code',2,2.6),('20-creator-tweak-knobs',2,2.4),('21-creator-creations-library',2,2.0),('22-creator-block-palette',2,2.0)]),
 ('market',   [('27-web-creation-code-and-remix',3,2.6),('26-web-market-browse',6,2.8)]),
 ('share',    [('still:share',0,2.6),('still:friends',0,2.6),('still:chat',0,2.6)]),
 ('together', [('31-multiplayer-skins-wide',3,3.2),('30-multiplayer-skins-green',4,2.8),('32-multiplayer-skins-night',3,3.0)]),
 (None,       [('end', 0, 6.0)]),
]

P_SHORT = [
 (None,       [('title', 0, 2.6)]),
 ('style',    [('52-players-closeup',2,1.9),('50-players-walk-run',2.5,1.8),('50-players-walk-run',11,1.6)]),
 ('explore',  [('02-explore-blossom-grove',2,1.6),('07-explore-coast-reef',4,1.4),('11-day-to-night-green',8,1.8)]),
 ('fly',      [('60-fly-phoenix',7,1.6)]),
 ('build',    [('08-build-cottage',5,1.8),('40-power-generator-street',8,2.0)]),
 ('craft',    [('64-craft-backpack-table',13,1.8)]),
 ('deep',     [('15-underground-vault-hall',3,1.6)]),
 ('warden',   [('41-boss-keepers',56.5,1.8)]),
 ('sovereign',[('41-boss-keepers',125.5,1.8)]),
 ('bellwright',[('41-boss-keepers',229.5,1.8)]),
 ('make',     [('19-creator-inside-the-code',2,2.0),('27-web-creation-code-and-remix',3,1.8)]),
 ('together', [('still:friends',0,2.0),('31-multiplayer-skins-wide',3,2.6),('30-multiplayer-skins-green',4,2.0)]),
 (None,       [('end', 0, 4.5)]),
]
if SHORT: P = [(c, [(a, b, ln if a in ('title', 'end') else round(ln * 1.3, 2)) for a, b, ln in l]) for c, l in P_SHORT]
# plan cut times, snapped to the music's strong onsets
shots = []
t = 0.0
for cap, lst in P:
    for i, (src, ss, ln) in enumerate(lst):
        shots.append(dict(cap=cap if i == 0 else None, src=src, ss=ss, t0=t, ln=ln))
        t += ln
for i in range(1, len(shots)):
    s = snap(shots[i]['t0'])
    if s - shots[i-1]['t0'] >= 1.2: shots[i]['t0'] = s
for i in range(len(shots)-1): shots[i]['ln'] = shots[i+1]['t0'] - shots[i]['t0']
total = shots[-1]['t0'] + shots[-1]['ln']
print('shots', len(shots), 'total %.1f' % total)

VF = 'scale=1920:1080:flags=lanczos,fps=60,setsar=1,format=yuv420p'
VF_CROP = f'scale=-2:{HT}:flags=lanczos,crop={W}:{HT},fps=60,setsar=1,format=yuv420p'
VF_FIT = f'split[a][b];[a]scale={W}:{HT}:force_original_aspect_ratio=increase,crop={W}:{HT},boxblur=40:5[bg];[b]scale={W}:-2:flags=lanczos[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2,fps=60,setsar=1,format=yuv420p'
FIT = ('64-','19-','20-','21-','22-','23-','24-','25-','26-','27-','28-','29-')
enc = ['-c:v','libx264','-crf','17','-preset','fast','-pix_fmt','yuv420p','-an']
parts = []
for i, s in enumerate(shots):
    f = f'{TMP}/s{i:02d}.mp4'
    d = s['ln']
    if s['src'] in ('title', 'end'):
        png = CARDS + CP + ('title.png' if s['src'] == 'title' else 'end.png')
        fade = f"fade=t=in:st=0:d=0.5" if s['src'] == 'title' else "fade=t=in:st=0:d=0.4,fade=t=out:st=%.2f:d=1.2" % (d-1.2)
        run('ffmpeg','-y','-loglevel','error','-loop','1','-framerate','60','-t',f'{d:.3f}','-i',png,'-vf',f"scale={W*5//4}:-1,zoompan=z='1+0.04*on/{int(d*60)}':d=1:s={W}x{HT}:fps=60,{fade},format=yuv420p",*enc,f)
    elif s['src'].startswith('still:'):
        png = ST + s['src'][6:] + '.png'
        run('ffmpeg','-y','-loglevel','error','-loop','1','-framerate','60','-t',f'{d:.3f}','-i',png,'-vf',f"scale=3200:-1,zoompan=z='1.0+0.10*on/{int(d*60)}':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d=1:s=1920x1080:fps=60,format=yuv420p" + (f",{VF_FIT}" if VERT else ""),*enc,f)
    else:
        run('ffmpeg','-y','-loglevel','error','-ss',str(s['ss']),'-t',f'{d:.3f}','-i',C+s['src']+'-take1.mp4','-vf',(VF if not VERT else (VF_FIT if s['src'].startswith(FIT) else VF_CROP)),*enc,f)
    parts.append(f)

# captions go on the first shot of a section
for i, s in enumerate(shots):
    if s['cap']:
        capf = f"{CARDS}{CP}cap-{s['cap']}.png"; f = parts[i]; g = f.replace('.mp4', 'c.mp4'); d = s['ln']
        sec = shots[i]; end = d
        # keep the caption up for the whole section
        j = i + 1
        while j < len(shots) and not shots[j]['cap'] and shots[j]['src'] not in ('end',): end += shots[j]['ln']; j += 1
        s['cap_len'] = min(end, 3.0)
caplist = [(i, s) for i, s in enumerate(shots) if s['cap']]
# overlay captions on the concatenated video instead, at section starts
lst = f'{TMP}/list.txt'
open(lst, 'w').write(''.join(f"file '{p}'\n" for p in parts))
run('ffmpeg','-y','-loglevel','error','-f','concat','-safe','0','-i',lst,'-c','copy',f'{TMP}/base.mp4')
ins = ['-i', f'{TMP}/base.mp4']; fc = []; last = '0:v'
for k, (i, s) in enumerate(caplist):
    mov = f"{TMP}/cap{k}.mov"
    dur = 2.6
    run('ffmpeg','-y','-loglevel','error','-loop','1','-framerate','60','-t',str(dur),'-i',f"{CARDS}{CP}cap-{s['cap']}.png",'-vf',f"format=rgba,fade=t=in:st=0:d=0.25:alpha=1,fade=t=out:st={dur-0.35}:d=0.35:alpha=1",'-c:v','qtrle',mov)
    ins += ['-itsoffset', f"{s['t0']+0.25:.3f}", '-i', mov]
    fc.append(f"[{last}][{k+1}:v]overlay=eof_action=pass:format=auto[v{k}]"); last = f'v{k}'
run('ffmpeg','-y','-loglevel','error',*ins,'-filter_complex',';'.join(fc),'-map',f'[{last}]','-c:v','libx264','-crf','17','-preset','fast','-pix_fmt','yuv420p',f'{TMP}/captioned.mp4')
# music: from the start, faded, matched to the length
run('ffmpeg','-y','-loglevel','error','-i',f'{TMP}/captioned.mp4','-stream_loop','-1','-i',MUSIC,'-filter_complex',f"[1:a]atrim=0:{total:.2f},afade=t=in:st=0:d=1.0,afade=t=out:st={total-3.5:.2f}:d=3.5,loudnorm=I=-14:TP=-1.5[a]",'-map','0:v','-map','[a]','-c:v','copy','-c:a','aac','-b:a','256k','-movflags','+faststart',f'{OUT}/potluck-trailer-{track}{SUFFIX}.mp4')
print('done', f'{OUT}/potluck-trailer-{track}{SUFFIX}.mp4')
