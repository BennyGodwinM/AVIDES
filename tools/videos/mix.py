import json,sys,subprocess
d,n=sys.argv[1:3]
w=json.load(open(f"{d}/{n}.audio.json"))
args=["ffmpeg","-y","-loglevel","error"]
for _,f in w: args+=["-i",f]
fl=";".join(f"[{i}]adelay={int(t*1000)}|{int(t*1000)}[a{i}]" for i,(t,_) in enumerate(w))
fl+=";"+"".join(f"[a{i}]" for i in range(len(w)))+f"amix=inputs={len(w)}:normalize=0,loudnorm=I=-16[o]"
subprocess.check_call(args+["-filter_complex",fl,"-map","[o]","-ar","48000",f"{d}/{n}.vo.wav"])
