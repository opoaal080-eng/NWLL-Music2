"""Real local PCM playback and shared-source handoff smoke/soak check."""
import json, pathlib, re, subprocess, time

APP="fun.nightwell.music"
OUT=pathlib.Path("android/screenshots")
OUT.mkdir(parents=True,exist_ok=True)
def adb(*args):
    return subprocess.check_output(["adb",*args],text=True,timeout=45)
def memory():
    raw=adb("shell","dumpsys","meminfo",APP)
    match=re.search(r"TOTAL PSS:\s*(\d+)",raw) or re.search(r"^\s*TOTAL\s+(\d+)",raw,re.M)
    if not match:raise RuntimeError("TOTAL PSS not found")
    return int(match.group(1))
def pid():
    return adb("shell","pidof",APP).strip()
samples=[]
errors=[]
process=""
try:
    adb("shell","wm","size","720x1280")
    adb("shell","wm","density","320")
    adb("shell","am","force-stop",APP)
    adb("logcat","-c")
    adb("shell","am","start","-W","-n",APP+"/.MainActivity","--ez","nativeSmoke","true","--es","screen","playback-soak")
    time.sleep(20)
    process=pid()
    assert process,"app process missing"
    started=time.monotonic()
    for i in range(10):
        if i==2:
            adb("shell","svc","wifi","disable")
            adb("shell","svc","data","disable")
        if i==5:
            adb("shell","svc","wifi","enable")
            adb("shell","svc","data","enable")
        assert pid()==process,"app process restarted or died"
        pss=memory()
        samples.append({"elapsed_seconds":round(time.monotonic()-started),"pss_kib":pss,"offline":2<=i<5})
        print("Memory sample",samples[-1],flush=True)
        time.sleep(12)
    logs=adb("logcat","-d","--pid="+process,"-s","NightwellSoak:I","AndroidRuntime:E")
    (OUT/"playback-log.txt").write_text(logs,encoding="utf-8")
    transitions=logs.count("TRANSITION ")
    handoffs=logs.count("HANDOFF ")
    assert "START" in logs and "AUDIBLE" in logs,"audio fixture did not play"
    assert transitions>=15,("too few transitions",transitions)
    assert handoffs>=5,("too few reusable-source handoffs",handoffs)
    assert "PLAYBACK_ERROR" not in logs and "FIXTURE_ERROR" not in logs and "FATAL EXCEPTION" not in logs,"playback failure"
    assert max(x["pss_kib"] for x in samples)<=samples[0]["pss_kib"]+100*1024,"memory grew more than 100 MiB after warmup"
except Exception as error:
    errors.append(str(error))
finally:
    for command in [("shell","svc","wifi","enable"),("shell","svc","data","enable"),("shell","wm","size","reset"),("shell","wm","density","reset")]:
        try:adb(*command)
        except Exception as error:errors.append(str(error))
    if process and not (OUT/"playback-log.txt").exists():
        try:(OUT/"playback-log.txt").write_text(adb("logcat","-d","--pid="+process,"-s","NightwellSoak:I","AndroidRuntime:E"),encoding="utf-8")
        except Exception:pass
    (OUT/"playback-soak.json").write_text(json.dumps({"samples":samples,"errors":errors,"source_commit":subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()},indent=2),encoding="utf-8")
if errors:raise RuntimeError("; ".join(errors))
print("Playback soak passed",flush=True)
