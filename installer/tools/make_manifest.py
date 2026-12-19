#!/usr/bin/env python3
"""Generate a stable release manifest from an actual Nightwell Music IPA."""
import argparse, hashlib, json, plistlib, zipfile
from pathlib import Path
from urllib.parse import urlparse
p=argparse.ArgumentParser()
p.add_argument("ipa",type=Path)
p.add_argument("--url",required=True)
p.add_argument("--output",type=Path,default=Path("stable.json"))
args=p.parse_args()
u=urlparse(args.url)
if u.scheme!="https" or u.hostname not in ("nightwell.fun","music.nightwell.fun") or u.username or u.password or u.port:
    p.error("IPA URL must be HTTPS on a Nightwell domain")
with zipfile.ZipFile(args.ipa) as archive:
    entries=[n for n in archive.namelist() if len(n.split("/"))==3 and n.startswith("Payload/") and n.endswith(".app/Info.plist")]
    if len(entries)!=1: p.error("Expected one main Info.plist")
    info=plistlib.loads(archive.read(entries[0]))
    if info.get("CFBundleIdentifier")!="fun.nightwell.music":p.error("Not the stable Nightwell Music IPA")
raw=args.ipa.read_bytes()
if not 0<len(raw)<=512*1024*1024:p.error("IPA too large or empty")
data={"bundle_id":info["CFBundleIdentifier"],"version":info["CFBundleShortVersionString"],"build":info["CFBundleVersion"],"ipa_url":args.url,"size":len(raw),"sha256":hashlib.sha256(raw).hexdigest()}
args.output.write_text(json.dumps(data,indent=2)+"\n",encoding="utf-8")
print(args.output)
