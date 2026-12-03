import sys,subprocess,statistics
f=sys.argv[1]
d=subprocess.run(['ffmpeg','-loglevel','error','-i',f,'-vf','scale=320:180,format=gray','-f','rawvideo','-'],capture_output=True).stdout
n=len(d)//57600; fr=[d[i*57600:(i+1)*57600] for i in range(n)]
df=[sum(abs(a-b) for a,b in zip(fr[i][::5],fr[i+1][::5]))/(57600/5) for i in range(n-1)]
print(f,n,'median %.3f max %.3f'%(statistics.median(df),max(df)))
