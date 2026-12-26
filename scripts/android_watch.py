#!/usr/bin/env python3
"""Discord's builds for Android (task 5.4.6), run by `.github/workflows/android-watch.yml`.

Discord's manifest API knows no Android, so the version comes from the app's public page in the Play
Store, which is where users get it. The page shows Stable only, and a release that goes out in
steps may be on some phones earlier. The APKs cannot be had there without a phone, so nothing is
taken apart here: a new version gets an issue, somebody with a phone checks it, and closing the
issue as completed says that PhoeCord works on it.

    python scripts/android_watch.py version              # what the Play Store has now, e.g. 359.24
    python scripts/android_watch.py report VERSION       # JSON: prefix, title, body, tried
    python scripts/android_watch.py closed               # JSON for the closed issue in $TITLE

Standard library only.
"""

import json
import os
import re
import sys
import time
import urllib.request

PAGE = "https://play.google.com/store/apps/details?id=com.discord&hl=en&gl=US"
AGENT = "app-version-watch/1.0"
TRIED = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "signatures", "android-tried.txt")
VERSION = r"\d{1,5}\.\d{1,5}(?:\.\d{1,5})?"


def version_of(page):
    """The version in the page's data, `[[["359.24 - Stable"]]`; None if the page has none."""
    found = set(re.findall(r'\[\[\["(' + VERSION + r')(?: - Stable)?"\]\]', page))
    return found.pop() if len(found) == 1 else None


def fetch():
    req = urllib.request.Request(PAGE, headers={"User-Agent": AGENT})
    with urllib.request.urlopen(req, timeout=60) as resp:
        return resp.read(16 << 20).decode("utf-8", "replace")


def cmd_version():
    for attempt in range(3):
        try:
            version = version_of(fetch())
        except OSError as e:
            print(f"the Play Store did not answer: {e}", file=sys.stderr)
            version = None
        if version:
            print(version)
            return
        if attempt < 2:
            time.sleep(10)
    # Not a quiet run: the page may have changed, and then new builds would be missed unseen.
    sys.exit("no version on the Play Store page")


def tried(version, path=TRIED):
    with open(path, encoding="utf-8") as f:
        lines = [line.split("#")[0].strip() for line in f]
    return version in lines


def report(version, known):
    if not re.fullmatch(VERSION, version):
        sys.exit("not a version")
    prefix = f"Discord build {version} (Android)"
    if known:
        state, body = "PhoeCord works", "PhoeCord was tried on this build and works (`signatures/android-tried.txt`)."
    else:
        state = "not checked yet"
        body = (
            f"The Play Store has Discord {version} for Android. PhoeCord has not been tried on it.\n\n"
            "To check, on a phone or emulator that got this version from the Play Store:\n\n"
            "1. Patch and install it (`docs/phase-5/ai/android-build-windows.md` or the installer).\n"
            "2. Phoenix starts, `adb logcat -s PhoeCord` says `alive` and `engine ready`.\n"
            "3. The PhoeCord row is in Discord's settings, `/phoecord plugins` answers, NoTrack works.\n\n"
            "If it works, add the version to `signatures/android-tried.txt` and close this issue as completed: "
            "#discord-apk-builds is told then. If it does not, write here what is missing."
        )
    return {"prefix": prefix, "title": f"{prefix}: {state}", "body": body, "tried": known}


def closed(title):
    m = re.match(rf"^Discord build ({VERSION}) \(Android\):", title)
    return {"version": m.group(1) if m else ""}


def main():
    cmd, args = (sys.argv[1] if len(sys.argv) > 1 else ""), sys.argv[2:]
    if cmd == "version" and not args:
        cmd_version()
    elif cmd == "report" and len(args) == 1:
        print(json.dumps(report(args[0], tried(args[0]))))
    elif cmd == "closed" and not args:
        print(json.dumps(closed(os.environ.get("TITLE", ""))))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
