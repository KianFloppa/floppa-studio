#!/usr/bin/env python3
"""After a GitHub release: writes updates/release.json from the build's build-info.json, then rebuild the site.

    python3 tools/write_release_json.py path/to/build-info.json [YYYY-MM-DD]
    python3 tools/build_site.py

release.json is what the download page, the setup script floppa_studio.bat and the app's update notice read.
A Linux build (build-info-linux.json) writes updates/linux.json and linux-beta.json.
A beta (version like 0.6.0-beta.2) writes updates/beta.json instead: only apps with "Get beta versions" on read it,
the download page and release.json stay on the stable version.
"""
import datetime, json, pathlib, sys, zoneinfo
ROOT = pathlib.Path(__file__).resolve().parent.parent
info = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8-sig"))
spec = json.loads((ROOT / "floppa.json").read_text(encoding="utf-8"))
# a beta can be built from its own branch (native features are tried there first), so main's floppa.json may still
# name the stable version
assert info["version"] == spec["version"] or "-beta." in info["version"], f"build is {info['version']}, floppa.json says {spec['version']}"
date = sys.argv[2] if len(sys.argv) > 2 else datetime.datetime.now(zoneinfo.ZoneInfo("Europe/Berlin")).date().isoformat()
rel = {"version": info["version"], "date": date, "sha256": info["sha256"], "sizeMB": info["sizeMB"],
       "obs": info["obs"], "aitum": info["aitum"],
       **({"base": info["base"], "updateSha256": info["updateSha256"], "updateSizeMB": info["updateSizeMB"]} if info.get("base") else {}),
       **({"setupSha256": info["setupSha256"], "setupSizeMB": info["setupSizeMB"]} if info.get("setupSha256") else {})}
beta = "-beta." in info["version"]
if info.get("platform") == "linux":
    # its own files. While there is no stable Linux version, linux.json names the newest test version too:
    # the app always reads it
    stable = ROOT / "updates" / "linux.json"
    names = ["linux-beta.json"]
    if not beta or not stable.exists() or "-beta." in json.loads(stable.read_text(encoding="utf-8"))["version"]:
        names.append("linux.json")
else:
    names = ["beta.json" if beta else "release.json"]
for name in names:
    (ROOT / "updates" / name).write_text(json.dumps(rel, indent=1) + "\n", encoding="utf-8")
name = names[0]
log = json.loads((ROOT / "updates" / "changelog.json").read_text(encoding="utf-8"))
for x in log:
    if x["version"] == info["version"] and not x.get("date"):
        x["date"] = date
(ROOT / "updates" / "changelog.json").write_text(json.dumps(log, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
print(f"updates/{name}:", rel)
