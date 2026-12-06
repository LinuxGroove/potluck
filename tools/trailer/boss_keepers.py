import json,math,sys
# boss_v3.py OUT RING_TIMES TOTAL : three keepers; the Bellwright's fight is in the belfry (46 south of the hollow)
rings=[float(x) for x in sys.argv[2].split(',')]; total=float(sys.argv[3]); out=sys.argv[1]
p=json.load(open('plans/old/41-boss-gloam.json'))
ev=[e for e in p['events'] if e['t']<44]
cam=[c for c in p['cam'] if c['t']<=38]
Y=-98.4
def stand(t,pitch,z=247.5,x=178.5): cam.append({"t":round(t,2),"at":[x,Y,z],"yaw":0,"pitch":pitch,"abs":True})
def ring_lamps(dz): return [(178+math.floor(math.cos((k+.5)*2*math.pi/8)*8+.5),-99,242+dz+math.floor(math.sin((k+.5)*2*math.pi/8)*8+.5)) for k in range(8)]
for i,r in enumerate(rings):
    end=rings[i+1] if i+1<len(rings) else total
    bel=(i==2); dz=46 if bel else 0
    ev+=[{"t":r-3,"answer":0},{"t":r-2,"answer":0},{"t":r+0.2,"hold":"Moon bell"}]
    for k in (1,2,4,7): ev.append({"t":r+k,"press":"interact"})
    stand(r-1,-22); stand(r+9,-22)
    if bel:
        # taken to the belfry: wide from its south end, boss wakes at the north
        stand(r+9.6,-4,295.5); stand(r+12,0,295.5); stand(r+18,4,297.5); stand(r+21,4,296)
        fight=r+23; zc=296
    else:
        stand(r+11,6); stand(r+16,9,251.5); stand(r+21,9,251.8); stand(r+23,3); fight=r+23; zc=247.5
    ev.append({"t":r+10.5,"hold":"Moonsilver sword"})
    lamps=ring_lamps(dz); t=fight
    # in the belfry the boss comes to the player; close in by walking up to it
    if bel: stand(fight+2,3,296.5)
    while t<end-6:
        ev.append({"t":round(t,1),"press":"attack"})
        if int(t*10)%30==0:
            ev.append({"t":round(t,1),"answer":0})
            for l in lamps: ev.append({"t":round(t,1),"put":list(l)+["Moon lamp"]})
        t+=0.5
    if bel: stand(end-1,3,296.5)
stand(total,3,296.5 if len(rings)>2 else 247.5)
p['events']=sorted(ev,key=lambda e:e['t']); p['cam']=sorted(cam,key=lambda c:c['t']); p['secs']=total
json.dump(p,open(f'plans/{out}.json','w'))
