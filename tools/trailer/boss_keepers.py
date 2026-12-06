import json,math,sys
rings=[float(x) for x in sys.argv[2].split(',')]   # times each bell is rung
total=float(sys.argv[3]); out=sys.argv[1]
p=json.load(open('plans/old/41-boss-gloam.json'))
ev=[e for e in p['events'] if e['t']<44]
cam=[c for c in p['cam'] if c['t']<=38]
Y=-98.4
def stand(t,pitch,z=247,x=178.5): cam.append({"t":t,"at":[x,Y,z],"yaw":0,"pitch":pitch,"abs":True})
lamps=[(178+math.floor(math.cos((k+.5)*2*math.pi/8)*8+.5),-99,242+math.floor(math.sin((k+.5)*2*math.pi/8)*8+.5)) for k in range(8)]
for i,r in enumerate(rings):
    end=rings[i+1] if i+1<len(rings) else total
    stand(r-1,-22,247.5); stand(r+3,-22,247.5); stand(r+5.5,6,247.5); stand(r+10,9,251.5); stand(r+15,9,251.8); stand(r+17,3,247.5)
    ev+=[{"t":r-3,"answer":0},{"t":r-2,"answer":0},{"t":r+0.2,"hold":"Moon bell"},{"t":r+1,"press":"interact"},{"t":r+2,"press":"interact"},{"t":r+5,"hold":"Moonsilver sword"}]
    t=r+17
    while t<end-6:
        ev.append({"t":round(t,1),"press":"attack"})
        if int(t*10)%30==0:
            for l in lamps: ev.append({"t":round(t,1),"put":list(l)+["Moon lamp"]})
        if int(t*10)%30==0: ev.append({"t":round(t,1),"answer":0})
        t+=0.5
stand(total,3)
p['events']=sorted(ev,key=lambda e:e['t']); p['cam']=cam; p['secs']=total
json.dump(p,open(f'plans/{out}.json','w'))
