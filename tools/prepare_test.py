#!/usr/bin/env python3
"""Real test of engine/horizon-prepare on the player's own Minecraft 26.3 files.

1. Fetches what prepare needs from Mojang's official servers into `.local/minecraft/26.3/`
   (server jar, client libraries in Maven layout, asset index and asset objects), checking every
   SHA-1 against Mojang's own version files. Files already present and correct are skipped.
2. Builds `horizon-prepare` and runs it with a Java runtime.
3. Runs `--check` on the result and prints what was produced.

Usage: python3 tools/prepare_test.py [--with-sounds] [--java-home DIR] [--dry-run]
  --dry-run   only print what would be downloaded (sizes), download nothing

Nothing here is committed: `.local/` is git-ignored. Needs Java 25 or newer (JAVA_HOME or --java-home).
"""
import argparse, hashlib, json, os, shutil, subprocess, sys, time, urllib.request
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MC = os.path.join(ROOT, ".local", "minecraft", "26.3")
STARLING = os.path.join(ROOT, "starling-mit")  # dev root: research-lock.json and the exporters' Java sources


def sha1(path):
    h = hashlib.sha1()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def good(path, want):
    return os.path.isfile(path) and sha1(path) == want


def fetch(url, dest, want):
    if good(dest, want):
        return 0
    os.makedirs(os.path.dirname(dest), exist_ok=True)
    tmp = dest + ".part"
    for attempt in range(3):
        try:
            urllib.request.urlretrieve(url, tmp)
            if sha1(tmp) == want:
                os.replace(tmp, dest)
                return os.path.getsize(dest)
        except Exception as e:  # network hiccup: retry
            err = e
        time.sleep(1)
    raise SystemExit(f"download failed or hash mismatch: {url}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--with-sounds", action="store_true")
    ap.add_argument("--java-home", default=os.environ.get("JAVA_HOME", ""))
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    # Use the exact 26.3 version file Starling pins (Mojang still serves it by hash). A newer republished
    # file is refused by horizon-prepare on purpose.
    pin = json.load(open(os.path.join(STARLING, "research-lock.json")))["minecraft"]["manifest_sha1"]
    vpath = os.path.join(MC, "version-pinned.json")
    fetch("https://piston-meta.mojang.com/v1/packages/%s/26.3.json" % pin, vpath, pin)
    ver = json.load(open(vpath))
    jobs = []  # (url, dest, sha1, size)
    srv = ver["downloads"]["server"]
    jobs.append((srv["url"], os.path.join(MC, "server.jar"), srv["sha1"], srv["size"]))
    for lib in ver["libraries"]:
        art = lib.get("downloads", {}).get("artifact")
        if not art:
            continue
        rules = lib.get("rules")
        if rules and not any(r["action"] == "allow" and ("os" not in r or r["os"].get("name") == "linux") for r in rules):
            continue
        jobs.append((art["url"], os.path.join(MC, "libraries-maven", art["path"]), art["sha1"], art["size"]))
    ai = ver["assetIndex"]
    idx_path = os.path.join(MC, "assets", "indexes", ai["id"] + ".json")
    fetch(ai["url"], idx_path, ai["sha1"])
    objects = json.load(open(idx_path))["objects"]
    for name, o in objects.items():
        if not args.with_sounds and name.startswith("minecraft/sounds"):
            continue
        h = o["hash"]
        jobs.append(("https://resources.download.minecraft.net/%s/%s" % (h[:2], h), os.path.join(MC, "assets", "objects", h[:2], h), h, o["size"]))

    need = [j for j in jobs if not good(j[1], j[2])]
    print(f"files needed: {len(jobs)}, missing: {len(need)}, to download: {sum(j[3] for j in need) / 1e6:.0f} MB")
    if args.dry_run:
        return
    done = 0
    with ThreadPoolExecutor(8) as ex:
        for n in ex.map(lambda j: fetch(j[0], j[1], j[2]), need):
            done += n
    print(f"downloaded {done / 1e6:.0f} MB, all hashes verified")

    env = dict(os.environ)
    if args.java_home:
        env["JAVA_HOME"] = args.java_home
    subprocess.check_call(["cargo", "build", "--release", "-p", "horizon-prepare"], cwd=ROOT)
    exe = os.path.join(ROOT, "target", "release", "horizon-prepare")
    out = os.path.join(ROOT, ".local", "prepare-out")
    cmd = [exe, "--prepare", "--root", STARLING, "--output", out,
           "--version-json", vpath,
           "--client-jar", os.path.join(MC, "client.jar"),
           "--server-jar", os.path.join(MC, "server.jar"),
           "--libraries-dir", os.path.join(MC, "libraries-maven"),
           "--assets-dir", os.path.join(MC, "assets")]
    if args.java_home:
        cmd += ["--java-home", args.java_home]
    print("running:", " ".join(cmd[:3]), "...")
    t0 = time.time()
    rc = subprocess.call(cmd, env=env)
    print(f"prepare exit code {rc} after {time.time() - t0:.0f} s")
    rc2 = subprocess.call([exe, "--check", "--root", STARLING, "--output", out], env=env)
    print(f"check exit code {rc2} (0 = complete)")
    files = sum(len(fs) for _, _, fs in os.walk(out)) if os.path.isdir(out) else 0
    print(f"output folder {out}: {files} files")
    sys.exit(rc or rc2)


if __name__ == "__main__":
    main()
