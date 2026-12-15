"""Package a local build and sign the disk image and Sparkle feed in Keychain."""
import argparse
import email.utils
import hashlib
import os
from pathlib import Path
import plistlib
import re
import subprocess
import xml.etree.ElementTree as ET

os.chdir(Path(__file__).resolve().parents[1])
repo = "Tauh8/FishMeeting"
bin_dir = Path(".build/artifacts/sparkle/Sparkle/bin")
app = Path("build/FishMeeting.app")
feed = Path("updates/appcast.xml")
sparkle = "http://www.andymatuschak.org/xml-namespaces/sparkle"
ET.register_namespace("sparkle", sparkle)


def run(*args):
    subprocess.run(args, check=True)


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--beta", action="store_true", help="Publish on the beta channel")
    parser.add_argument("--built", action="store_true", help="Use the already packaged release app")
    args = parser.parse_args()
    if not args.built:
        run("swift", "test", "-j", "6")
        run("Scripts/package-companion.sh", "release")

    run("codesign", "--verify", "--deep", "--strict", app)
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    if info != plistlib.loads(Path("Support/MeetingCompanion-Info.plist").read_bytes()):
        raise SystemExit("Rebuild the app after editing the release metadata.")
    build, version = info["CFBundleVersion"], info["CFBundleShortVersionString"]
    if not re.fullmatch(r"[0-9]+(\.[0-9]+){2}(-beta\.[0-9]+)?", version) or not build.isdigit():
        raise SystemExit("Expected x.y.z or x.y.z-beta.n and a numeric build.")
    if ("-beta." in version) != args.beta:
        raise SystemExit("Version suffix and --beta disagree.")
    account = info["CFBundleIdentifier"]
    if output(bin_dir / "generate_keys", "--account", account, "-p") != info["SUPublicEDKey"]:
        raise SystemExit("The release key in Keychain does not match the embedded public key.")
    sign = (bin_dir / "sign_update", "--account", account)
    ns = "{" + sparkle + "}"
    previous = []
    if feed.exists():
        run(*sign, "--verify", feed)
        previous = ET.parse(feed).findall("channel/item")
        if any(int(i.findtext(ns + "version")) >= int(build) for i in previous):
            raise SystemExit("Build number must increase for every release.")

    dest = Path("build/releases") / ("v" + version)
    dest.mkdir(exist_ok=True, parents=True)
    dmg = dest / f"FishMeeting-{version}-arm64.dmg"
    if dmg.exists():
        raise SystemExit(f"Refusing to overwrite {dmg}")
    run("swift", "Scripts/dmg-background.swift", "build")
    run("dmgbuild", "-s", "Scripts/dmg-settings.py", "FishMeeting", dmg)
    run("hdiutil", "verify", "-quiet", dmg)
    signature = output(*sign, "-p", dmg)
    run(*sign, "--verify", dmg, signature)
    root = ET.Element("rss", version="2.0")
    channel = ET.SubElement(root, "channel")
    ET.SubElement(channel, "title").text = "FishMeeting"
    ET.SubElement(channel, "link").text = f"https://github.com/{repo}/releases"
    item = ET.SubElement(channel, "item")
    ET.SubElement(item, "title").text = f"FishMeeting {version}"
    ET.SubElement(item, "pubDate").text = email.utils.formatdate(usegmt=True)
    ET.SubElement(item, ns + "version").text = build
    ET.SubElement(item, ns + "shortVersionString").text = version
    ET.SubElement(item, ns + "minimumSystemVersion").text = info["LSMinimumSystemVersion"]
    if args.beta:
        ET.SubElement(item, ns + "channel").text = "beta"
    ET.SubElement(item, "enclosure", {
        "url": f"https://github.com/{repo}/releases/download/v{version}/{dmg.name}",
        "length": str(dmg.stat().st_size), "type": "application/octet-stream",
        ns + "edSignature": signature,
    })
    # Beta clients also accept stable releases. Keep the previous stable for opt-outs.
    for old in [i for i in previous if i.find(ns + "channel") is None][:2]:
        channel.append(old)
    manifest = dest / "appcast.xml"
    ET.indent(root)
    ET.ElementTree(root).write(manifest, encoding="utf-8", xml_declaration=True)
    run(*sign, manifest)
    run(*sign, "--verify", manifest)
    checksum = hashlib.sha256(dmg.read_bytes()).hexdigest()
    (dest / "SHA256SUMS").write_text(f"{checksum}  {dmg.name}\n", encoding="utf-8")
    print(f"Upload all three files in {dest}. After publishing, copy {manifest} to {feed}.")


if __name__ == "__main__":
    main()
