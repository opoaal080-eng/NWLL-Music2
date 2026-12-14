#!/usr/bin/env python3
"""Configure iOS release channels only in the CI checkout."""
import argparse
import plistlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASE = "fun.nightwell.music"
parser = argparse.ArgumentParser()
parser.add_argument("--variant", choices=("stable", "test"), required=True)
parser.add_argument("--verify-app", type=Path)
args = parser.parse_args()
test = args.variant == "test"
bundle = BASE + (".test" if test else "")
scheme = "nightwell-test" if test else "nightwell"
display = "Nightwell Test" if test else "Nightwell Music"

if args.verify_app:
    app = args.verify_app
    with (app / "Info.plist").open("rb") as f:
        info = plistlib.load(f)
    with (app / "PlugIns/NightwellWidgets.appex/Info.plist").open("rb") as f:
        widget = plistlib.load(f)
    assert info["CFBundleIdentifier"] == bundle, info["CFBundleIdentifier"]
    assert info["CFBundleDisplayName"] == display, info["CFBundleDisplayName"]
    assert widget["CFBundleIdentifier"] == bundle + ".widgets", widget["CFBundleIdentifier"]
    schemes = [s for item in info.get("CFBundleURLTypes", []) for s in item.get("CFBundleURLSchemes", [])]
    assert scheme in schemes, schemes
    assert (not test or "nightwell" not in schemes), schemes
    for target, filename in (("NightwellMusic", "NightwellMusic.entitlements"), ("NightwellWidgets", "NightwellWidgets.entitlements")):
        with (ROOT / target / filename).open("rb") as f:
            entitlements = plistlib.load(f)
        assert entitlements["com.apple.security.application-groups"] == ["group." + bundle], entitlements
    print("Verified", args.variant, bundle, display, scheme)
    raise SystemExit(0)

if not test:
    print("Stable build: preserving original identifiers and data containers")
    raise SystemExit(0)

project = ROOT / "project.swift.yml"
spec = project.read_text(encoding="utf-8")
assert "PRODUCT_BUNDLE_IDENTIFIER: " + BASE + "\n" in spec
assert "PRODUCT_BUNDLE_IDENTIFIER: " + BASE + ".test\n" not in spec
spec = spec.replace(BASE, bundle)
spec = spec.replace("CFBundleDisplayName: Nightwell Music", "CFBundleDisplayName: Nightwell Test")
spec = spec.replace("CFBundleURLSchemes: [nightwell]", "CFBundleURLSchemes: [nightwell-test]")
project.write_text(spec, encoding="utf-8")

# Keep app/widget identifiers and pairing namespaces separate; the backend URL stays unchanged.
for folder in ("NightwellMusic", "NightwellWidgets", "NightwellWidgetShared"):
    for file in (ROOT / folder).rglob("*.swift"):
        source = file.read_text(encoding="utf-8")
        updated = source.replace(BASE, bundle).replace("nightwell://", "nightwell-test://")
        updated = updated.replace('url.scheme == "nightwell"', 'url.scheme == "nightwell-test"')
        updated = updated.replace('url.scheme?.lowercased() == "nightwell"', 'url.scheme?.lowercased() == "nightwell-test"')
        if updated != source:
            file.write_text(updated, encoding="utf-8")

# Do not read the stable App Group even if a signer declares it in Info.plist.
storage = ROOT / "NightwellWidgetShared/NightwellWidgetState.swift"
source = storage.read_text(encoding="utf-8")
anchor = 'guard name.hasPrefix("group."), !candidates.contains(name) else { continue }'
assert source.count(anchor) == 1
source = source.replace(anchor, 'guard name.hasPrefix("group."), name != "group.fun.nightwell.music", !candidates.contains(name) else { continue }')
storage.write_text(source, encoding="utf-8")
print("Test build configured:", bundle, display, scheme)
