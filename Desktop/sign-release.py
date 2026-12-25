#!/usr/bin/env python3
"""Sign exactly the tested Mac Rust DMG, using Keychain locally or Sparkle stdin on CI."""
from pathlib import Path
import argparse
import email.utils
import hashlib
import json
import os
import plistlib
import re
import subprocess
import xml.etree.ElementTree as ET

import macos_sign

os.chdir(Path(__file__).resolve().parents[1])
repo = "Tauh8/FishMeeting"
tools = Path("Desktop/target/assets/Sparkle/bin")
feed = Path("updates/macos-rust.xml")
sparkle = "http://www.andymatuschak.org/xml-namespaces/sparkle"
ET.register_namespace("sparkle", sparkle)
ns = "{" + sparkle + "}"


def run(*args):
    subprocess.run(args, check=True)


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--publish", action="store_true", help="Publish to the existing tag using gh")
    parser.add_argument("--ci", action="store_true", help="Use the existing Sparkle key via stdin")
    parser.add_argument("--probe", action="store_true", help="Test signing without emitting a feed")
    args = parser.parse_args()
    if (args.publish and args.ci) or (args.probe and not args.ci):
        parser.error("CI never publishes. --probe requires --ci.")
    key = macos_sign.required("SPARKLE_PRIVATE_KEY").strip() if args.ci else None
    info = plistlib.loads(Path("Desktop/Info.plist").read_bytes())
    build, version = info["CFBundleVersion"], info["CFBundleShortVersionString"]
    if not re.fullmatch(r"[0-9]+(\.[0-9]+){2}(-beta\.[0-9]+)?", version) or not build.isdigit():
        raise SystemExit("Invalid macOS version")
    tag = "desktop-v" + version
    dest = Path("build/releases") / tag
    dmg = dest / f"FishMeeting-{version}-arm64.dmg"
    manifest = dest / feed.name
    checksum = dest / "SHA256SUMS"
    if checksum.read_text().split() != [hashlib.sha256(dmg.read_bytes()).hexdigest(), dmg.name]:
        raise SystemExit("DMG checksum mismatch")
    macos_sign.validate(dmg)
    account = "local.fishmeeting.meeting-companion"
    if not args.ci and output(tools / "generate_keys", "--account", account, "-p") != info["SUPublicEDKey"]:
        raise SystemExit("Release public key mismatch")

    def sign(*params):
        if args.ci and not key:
            raise SystemExit("Empty Sparkle key")
        source = ("--ed-key-file", "-") if args.ci else ("--account", account)
        return subprocess.check_output(
            [tools / "sign_update", *source, *params], text=True, input=key + "\n" if key else None
        ).strip()

    sign("--verify", feed)
    previous = ET.parse(feed).findall("channel/item")
    if not args.probe and any(int(item.findtext(ns + "version")) >= int(build) for item in previous):
        raise SystemExit("Build must increase")
    signature = sign("-p", dmg)
    sign("--verify", dmg, signature)
    run("swift", "Desktop/verify-update.swift", info["SUPublicEDKey"], dmg, signature)
    rss = ET.Element("rss", version="2.0")
    channel = ET.SubElement(rss, "channel")
    ET.SubElement(channel, "title").text = "FishMeeting"
    ET.SubElement(channel, "link").text = f"https://github.com/{repo}/releases"
    item = ET.SubElement(channel, "item")
    ET.SubElement(item, "title").text = f"FishMeeting {version}"
    ET.SubElement(item, "pubDate").text = email.utils.formatdate(usegmt=True)
    ET.SubElement(item, ns+"version").text = build
    ET.SubElement(item, ns+"shortVersionString").text = version
    ET.SubElement(item, ns+"minimumSystemVersion").text = info["LSMinimumSystemVersion"]
    beta = "-beta." in version
    if beta:
        ET.SubElement(item, ns+"channel").text = "beta"
    ET.SubElement(item, "enclosure", {
        "url": f"https://github.com/{repo}/releases/download/{tag}/{dmg.name}",
        "length": str(dmg.stat().st_size), "type": "application/octet-stream", ns+"edSignature": signature,
    })
    for old in [i for i in previous if i.find(ns+"channel") is None][:2]:
        channel.append(old)
    ET.indent(rss)
    pending = dest / ".pending.xml"
    try:
        ET.ElementTree(rss).write(pending, encoding="utf-8", xml_declaration=True)
        sign(pending)
        sign("--verify", pending)
        if args.probe:
            print("Sparkle signing probe passed. No update feed generated for publication.")
            return
        pending.replace(manifest)
    finally:
        pending.unlink(missing_ok=True)
    if args.publish:
        draft = json.loads(output("gh", "release", "view", tag, "--repo", repo, "--json", "isDraft,assets"))
        windows = {f"FishMeeting-{version}-windows-x64.zip", "SHA256SUMS-windows"}
        if not draft["isDraft"] or not windows.issubset({a["name"] for a in draft["assets"] if a["size"]}):
            raise SystemExit("Wait for the Windows workflow to prepare the desktop release draft")
        run("gh", "release", "upload", tag, "--repo", repo, dmg, checksum, manifest, "--clobber")
        run("gh", "release", "edit", tag, "--repo", repo, "--draft=false",
            "--prerelease" if beta else "--latest", "--notes-file", "Desktop/RELEASE.md")
    print(f"Verify the public downloads before copying {manifest} to {feed}.")


if __name__ == "__main__":
    main()
