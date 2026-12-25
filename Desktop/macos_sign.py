#!/usr/bin/env python3
"""Sign FishMeeting inside out. Keep PKCS#12, notary and Sparkle credentials in separate CI steps."""
import argparse
import base64
from contextlib import contextmanager
import json
import os
from pathlib import Path
import plistlib
import re
import secrets
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "build/macos-rust/FishMeeting.app"
INFO = ROOT / "Desktop/Info.plist"
VERSION = plistlib.loads(INFO.read_bytes())["CFBundleShortVersionString"]
DMG = ROOT / f"build/releases/desktop-v{VERSION}/FishMeeting-{VERSION}-arm64.dmg"
ENTITLEMENTS = ROOT / "Desktop/FishMeeting.entitlements"


def run(*args, capture=False, check=True):
    # Never propagate signing material to tools, or print a full command on failure.
    result = subprocess.run(args, check=False, text=True, stdout=subprocess.PIPE if capture else None)
    if check and result.returncode:
        raise SystemExit(f"{Path(args[0]).name} {args[1]} failed ({result.returncode})")
    return result


def required(name):
    value = os.environ.pop(name, "")
    if not value:
        raise SystemExit(f"Missing {name} in the macos-release environment")
    return value


def identity_from(output):
    matches = re.findall(r'^\s*\d+\)\s+([A-Fa-f0-9]{40}) "Developer ID Application: [^"]+"', output, re.M)
    if len(matches) != 1:
        raise SystemExit("Expected exactly one valid Developer ID Application certificate with private key")
    return matches[0]


@contextmanager
def identity(bundle, password):
    with tempfile.TemporaryDirectory(prefix="fm-sign-") as temp:
        keychain = Path(temp) / "release.keychain-db"
        pkcs = Path(temp) / "certificate.p12"
        pkcs.write_bytes(bundle)
        unlock = secrets.token_hex(32)
        original = run("security", "list-keychains", "-d", "user", capture=True).stdout
        previous = [s.strip().strip('"') for s in original.splitlines() if s.strip()]
        run("security", "create-keychain", "-p", unlock, keychain)
        try:
            run("security", "set-keychain-settings", "-lut", "1200", keychain)
            run("security", "unlock-keychain", "-p", unlock, keychain)
            run("security", "import", pkcs, "-k", keychain, "-P", password, "-T", "/usr/bin/codesign")
            pkcs.unlink()
            run("security", "set-key-partition-list", "-S", "apple-tool:,apple:,codesign:",
                "-s", "-k", unlock, keychain, capture=True)
            run("security", "list-keychains", "-d", "user", "-s", keychain, *previous)
            valid = run("security", "find-identity", "-v", "-p", "codesigning", keychain, capture=True)
            yield identity_from(valid.stdout), keychain
        finally:
            try:
                run("security", "list-keychains", "-d", "user", "-s", *previous)
            finally:
                run("security", "delete-keychain", keychain)


def components(app):
    frameworks = app / "Contents/Frameworks"
    sparkle = frameworks / "Sparkle.framework"
    version = sparkle / "Versions/B"
    return [
        (version / "XPCServices/Installer.xpc", []),
        (version / "XPCServices/Downloader.xpc", ["--preserve-metadata=entitlements"]),
        (version / "Autoupdate", []),
        (version / "Updater.app", []),
        (sparkle, []),
        (frameworks / "libonnxruntime.dylib", []),
        (app, ["--entitlements", ENTITLEMENTS]),
    ]


def verify(path, team=None):
    if team and not re.fullmatch(r"[A-Z0-9]{10}", team):
        raise SystemExit("Invalid Apple Team ID")
    # Apple-issued Developer ID Application leaf and Developer ID intermediate.
    req = ("anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists "
           "and certificate leaf[field.1.2.840.113635.100.6.1.13] exists")
    if team:
        req += f' and certificate leaf[subject.OU] = "{team}"'
    run("codesign", "--verify", "--strict", "-R", "=" + req, path)
    if path.suffix == ".app":
        run("codesign", "--verify", "--deep", "--strict", path)
        if (path / "Contents/Info.plist").read_bytes() != INFO.read_bytes():
            raise SystemExit("Unexpected application metadata")


def sign(path, sha, keychain, team):
    cmd = ("codesign", "--force", "--timestamp", "--keychain", keychain, "--sign", sha)
    if path.suffix == ".app":
        for component, options in components(path):
            if not component.exists() or component.is_symlink():
                raise SystemExit(f"Missing or linked signing target {component.name}")
            run(*cmd, "--options", "runtime", *options, component)
            run("codesign", "--verify", "--strict", component)
        verify(path, team)
    else:
        run(*cmd, "--identifier", "local.fishmeeting.rust.dmg", path)
        verify(path, team)


def accepted(payload):
    return payload.get("status") == "Accepted" and bool(payload.get("id"))


def notarize(path, team):
    apple_id = required("APPLE_ID")
    password = required("APPLE_APP_PASSWORD")
    verify(path, team)
    auth = ("--apple-id", apple_id, "--team-id", team, "--password", password)
    with tempfile.TemporaryDirectory(prefix="fm-notary-") as temp:
        upload = path
        if path.suffix == ".app":
            upload = Path(temp) / "FishMeeting.zip"
            run("ditto", "-c", "-k", "--keepParent", path, upload)
        # Submit only once. Print the job ID immediately, including on slow first submissions.
        result = run("xcrun", "notarytool", "submit", upload, *auth,
                     "--output-format", "json", "--no-progress", capture=True)
        job = json.loads(result.stdout)["id"]
        print(f"Apple notarization {path.name} · {job}", flush=True)
        response = run("xcrun", "notarytool", "wait", job, *auth, "--timeout", "45m",
                       "--output-format", "json", capture=True, check=False)
        data = json.loads(run("xcrun", "notarytool", "info", job, *auth,
                              "--output-format", "json", capture=True).stdout)
        if response.returncode or not accepted(data) or data["id"] != job:
            run("xcrun", "notarytool", "log", job, *auth, check=False)
            raise SystemExit("Apple did not accept this submission; release stopped")
    run("xcrun", "stapler", "staple", path)
    validate(path, team)


def validate(path, team=None):
    verify(path, team)
    run("xcrun", "stapler", "validate", path)
    if path.suffix == ".app":
        run("spctl", "--assess", "--type", "execute", "--verbose=2", path)
    else:
        run("spctl", "--assess", "--type", "open", "--context", "context:primary-signature",
            "--verbose=2", path)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["sign", "notarize", "validate"])
    parser.add_argument("kind", choices=["app", "dmg"])
    args = parser.parse_args()
    target = APP if args.kind == "app" else DMG
    if args.action == "validate":
        return validate(target)
    team = required("APPLE_TEAM_ID")
    if args.action == "notarize":
        return notarize(target, team)
    bundle = base64.b64decode(required("MACOS_CERTIFICATE_P12"), validate=True)
    password = required("MACOS_CERTIFICATE_PASSWORD")
    with identity(bundle, password) as (sha, keychain):
        sign(target, sha, keychain, team)


if __name__ == "__main__":
    main()
