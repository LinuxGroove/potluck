import sys,subprocess,statistics
for f in sys.argv[1:]:
    d=subprocess.run(['ffmpeg','-loglevel','error','-t','8','-i',f,'-vf','fps=30,scale=320:180,format=gray','-f','rawvideo','-'],capture_output=True).stdout
    n=len(d)//57600; fr=[d[i*57600:(i+1)*57600] for i in range(n)]
    df=[sum(abs(a-b) for a,b in zip(fr[i][::5],fr[i+1][::5]))/(57600/5) for i in range(n-1)]
    late=statistics.median(df[150:]) if len(df)>160 else statistics.median(df)
    print(f.split('/')[-1], 'first4s mean %.2f max %.2f | later median %.2f'%(statistics.mean(df[:120]),max(df[:120]),late))
