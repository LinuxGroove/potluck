import sys,subprocess,statistics
f=sys.argv[1]
d=subprocess.run(['ffmpeg','-loglevel','error','-i',f,'-vf','scale=320:180,format=gray','-f','rawvideo','-'],capture_output=True).stdout
n=len(d)//57600; fr=[d[i*57600:(i+1)*57600] for i in range(n)]
df=[sum(abs(a-b) for a,b in zip(fr[i][::5],fr[i+1][::5]))/(57600/5) for i in range(n-1)]
m=statistics.median(df)
print(f.split('/')[-1],'median %.2f'%m,'spikes>3x:',[(i,round(x,1)) for i,x in enumerate(df) if x>3*m][:6])
