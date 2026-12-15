"""Verify a release using the project's trust anchor. Requires OpenSSL 3+."""
import base64
import hashlib
from pathlib import Path
import plistlib
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
import xml.etree.ElementTree as ET

assets = Path(sys.argv[1])
info = plistlib.loads(Path("Support/MeetingCompanion-Info.plist").read_bytes())
key = base64.b64decode(info["SUPublicEDKey"], validate=True)


def verify(data, signature):
    with TemporaryDirectory() as temp:
        folder = Path(temp)
        # SubjectPublicKeyInfo, id-Ed25519 (RFC 8410).
        (folder / "public.der").write_bytes(bytes.fromhex("302a300506032b6570032100") + key)
        (folder / "sig").write_bytes(base64.b64decode(signature, validate=True))
        (folder / "data").write_bytes(data)
        subprocess.run(["openssl", "pkeyutl", "-verify", "-pubin", "-inkey", "public.der",
                        "-keyform", "DER", "-sigfile", "sig", "-rawin", "-in", "data"],
                       cwd=folder, check=True)


xml, _, footer = (assets / "appcast.xml").read_bytes().partition(b"<!-- sparkle-signatures:")
match = re.fullmatch(rb"\s*edSignature: (\S+)\s+length: (\d+)\s*-->\s*", footer)
if not match or int(match[2]) != len(xml):
    raise SystemExit("Missing or malformed feed signature")
verify(xml, match[1])
item = ET.fromstring(xml).find("channel/item")
ns = "{http://www.andymatuschak.org/xml-namespaces/sparkle}"
version = info["CFBundleShortVersionString"]
name = f"FishMeeting-{version}-arm64.dmg"
attachment = item.find("enclosure")
url = f"https://github.com/Tauh8/FishMeeting/releases/download/v{version}/{name}"
if (item.findtext(ns + "version") != info["CFBundleVersion"]
        or item.findtext(ns + "shortVersionString") != version
        or attachment.get("url") != url):
    raise SystemExit("Wrong release metadata")
archive = (assets / name).read_bytes()
if len(archive) != int(attachment.get("length")):
    raise SystemExit("Unexpected DMG size")
verify(archive, attachment.get(ns + "edSignature"))
if (assets / "SHA256SUMS").read_text().strip() != hashlib.sha256(archive).hexdigest() + "  " + name:
    raise SystemExit("Incorrect SHA-256")
print(f"Verified FishMeeting {version} feed, disk image and checksum")
