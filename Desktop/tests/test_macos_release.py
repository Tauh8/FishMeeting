import importlib.util
import json
import os
from pathlib import Path
import plistlib
import runpy
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

DESKTOP = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(DESKTOP))
import macos_sign as mac

TEAM = "A123456789"
SHA = "A" * 40
IDENTITY = f'  1) {SHA} "Developer ID Application: Example ({TEAM})"'
AUTH = {"APPLE_ID": "test@example.com", "APPLE_APP_PASSWORD": "dummy"}


class SigningTests(unittest.TestCase):
    def test_only_one_distribution_identity(self):
        self.assertEqual(mac.identity_from(IDENTITY), SHA)
        for text in ("", IDENTITY.replace("Developer ID Application", "Apple Development"),
                     IDENTITY + "\n" + IDENTITY):
            with self.assertRaises(SystemExit):
                mac.identity_from(text)

    def test_restores_keychain_after_failure(self):
        def fake(*cmd, **options):
            if cmd[1] == "find-identity":
                return SimpleNamespace(stdout=IDENTITY)
            return SimpleNamespace(stdout='    "/Users/example/login.keychain-db"\n')
        with patch.object(mac, "run", side_effect=fake) as calls:
            with self.assertRaisesRegex(RuntimeError, "failed"):
                with mac.identity(b"fixture", "dummy") as (fingerprint, path):
                    self.assertEqual(fingerprint, SHA)
                    self.assertFalse((path.parent / "certificate.p12").exists())
                    raise RuntimeError("failed")
            self.assertFalse(path.parent.exists())
            self.assertEqual(calls.call_args_list[-2].args[-1], "/Users/example/login.keychain-db")
            self.assertEqual(calls.call_args_list[-1].args[1], "delete-keychain")

    def test_sign_inside_out(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(mac, "run") as calls:
            app = Path(tmp) / "FishMeeting.app"
            for path, _ in mac.components(app):
                path.mkdir(parents=True, exist_ok=True)
            (app / "Contents/Info.plist").write_bytes(mac.INFO.read_bytes())
            mac.sign(app, SHA, Path(tmp) / "test.keychain", TEAM)
            signing = [call.args for call in calls.call_args_list if "--sign" in call.args]
            self.assertEqual([cmd[-1].name for cmd in signing],
                             ["Installer.xpc", "Downloader.xpc", "Autoupdate", "Updater.app",
                              "Sparkle.framework", "FishMeeting.app"])
            for cmd in signing:
                self.assertIn("--timestamp", cmd)
                self.assertIn("runtime", cmd)
                self.assertNotIn("--deep", cmd)
            self.assertIn(mac.ENTITLEMENTS, signing[-1])
            self.assertTrue(any(TEAM in str(call.args) for call in calls.call_args_list))

    def test_notary_result_must_match_and_be_accepted(self):
        for status, job, code in [("Invalid", "a", 0), ("In Progress", "a", 1),
                                  ("Accepted", "b", 0), ("Accepted", "a", 0)]:
            with self.subTest(status=status, job=job), patch.dict(os.environ, AUTH):
                def fake(*cmd, **options):
                    value = {"id": "a"} if "submit" in cmd else {"id": job, "status": status}
                    return SimpleNamespace(stdout=json.dumps(value), returncode=code)
                with patch.object(mac, "run", side_effect=fake) as calls:
                    ok = status == "Accepted" and job == "a"
                    if ok:
                        mac.notarize(mac.DMG, TEAM)
                    else:
                        with self.assertRaises(SystemExit):
                            mac.notarize(mac.DMG, TEAM)
                    commands = [call.args for call in calls.call_args_list]
                    self.assertEqual(sum("submit" in cmd for cmd in commands), 1)
                    self.assertEqual(any("staple" in cmd for cmd in commands), ok)
                    self.assertEqual(any("spctl" in cmd for cmd in commands), ok)

    def test_invalid_team_and_missing_secret_stop_early(self):
        with patch.dict(os.environ, {}, clear=True), patch.object(mac, "run") as calls:
            with self.assertRaises(SystemExit):
                mac.verify(mac.APP, 'bad"team')
            with self.assertRaises(SystemExit):
                mac.notarize(mac.DMG, TEAM)
            calls.assert_not_called()

    def test_certificate_choice_requires_consent(self):
        setup = runpy.run_path(str(DESKTOP / "setup-macos-release.command"))
        select = setup["certificate"]
        with patch.dict(select.__globals__, login_certificate=lambda: ("Example", b"fixture")), \
                patch("subprocess.check_output") as export, patch("builtins.input", return_value=""), \
                self.assertRaises(SystemExit):
            select()
        export.assert_not_called()

    def test_automatic_packaging_uses_pipe_and_different_passwords(self):
        setup = runpy.run_path(str(DESKTOP / "setup-macos-release.command"))
        select = setup["certificate"]
        with patch.dict(select.__globals__, login_certificate=lambda: ("Example", b"fixture"),
                        certificate_values=lambda data, password: (data, password)), \
                patch("subprocess.check_output", return_value=b"p12") as export, \
                patch("builtins.input", return_value="1"):
            data, password = select()
            self.assertEqual(data, b"p12")
            self.assertNotIn(password, str(export.call_args.args))
            self.assertEqual(export.call_args.kwargs["input"].splitlines()[1], password.encode())
            self.assertNotEqual(password, select()[1])

    def test_setup_limits_environment_before_upload(self):
        setup = runpy.run_path(str(DESKTOP / "setup-macos-release.command"))
        env = '{"deployment_branch_policy":{"custom_branch_policies":true}}'
        existing = '{"total_count":1,"branch_policies":[{"type":"branch","name":"*"}]}'
        function = setup["configure_environment"]
        from unittest.mock import Mock
        api = Mock(side_effect=["macos-release", env, existing])
        with patch.dict(function.__globals__, gh=api), self.assertRaises(SystemExit):
            function()
        self.assertEqual(api.call_count, 3)


@unittest.skipUnless(sys.platform == "darwin", "Sparkle tools require macOS")
class SparkleTests(unittest.TestCase):
    def test_ci_probe_and_signed_feed(self):
        # Real signing tools with a new disposable key and a small fake archive.
        tool = DESKTOP / "target/assets/Sparkle/bin/sign_update"
        self.assertTrue(tool.exists(), "Run prepare-sparkle.sh before the test suite")
        spec = importlib.util.spec_from_file_location("release", DESKTOP / "sign-release.py")
        release = importlib.util.module_from_spec(spec)
        previous = Path.cwd()
        self.addCleanup(os.chdir, previous)
        spec.loader.exec_module(release)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            os.chdir(root)
            (root / "Desktop").mkdir()
            (root / "Desktop/verify-update.swift").symlink_to(DESKTOP / "verify-update.swift")
            release.tools = tool.parent
            release.feed.parent.mkdir()
            keys = subprocess.check_output(["swift", "-e", """
                import Foundation
                import CryptoKit
                let k = Curve25519.Signing.PrivateKey()
                print(k.rawRepresentation.base64EncodedString())
                print(k.publicKey.rawRepresentation.base64EncodedString())
            """], text=True).splitlines()
            info = plistlib.loads(mac.INFO.read_bytes())
            info.update(SUPublicEDKey=keys[1], CFBundleVersion="2", CFBundleShortVersionString="1.1.0")
            metadata = Path("Desktop/Info.plist")
            metadata.write_bytes(plistlib.dumps(info))
            out = Path("build/releases/desktop-v1.1.0")
            out.mkdir(parents=True)
            dmg = out / "FishMeeting-1.1.0-arm64.dmg"
            dmg.write_bytes(b"fixture")
            checksum = out / "SHA256SUMS"
            checksum.write_text(release.hashlib.sha256(dmg.read_bytes()).hexdigest() + "  " + dmg.name)
            release.feed.write_text(f'<rss xmlns:sparkle="{release.sparkle}"><channel><item>'
                                    '<sparkle:version>1</sparkle:version></item></channel></rss>')
            subprocess.run([tool, "--ed-key-file", "-", release.feed], input=keys[0] + "\n",
                           text=True, check=True)
            original = release.feed.read_bytes()
            dest = out / release.feed.name

            def invoke(*args):
                with patch.object(mac, "validate") as gate, \
                        patch.dict(os.environ, SPARKLE_PRIVATE_KEY=keys[0]), \
                        patch.object(sys, "argv", ["sign-release.py", "--ci", *args]):
                    release.main()
                    gate.assert_called_once_with(dmg)
                    self.assertNotIn("SPARKLE_PRIVATE_KEY", os.environ)

            invoke("--probe")
            self.assertFalse(dest.exists())
            self.assertFalse((out / ".pending.xml").exists())
            invoke()
            self.assertEqual(release.feed.read_bytes(), original)
            self.assertEqual(release.ET.parse(dest).findtext("channel/item/" + release.ns + "version"), "2")
            release.feed.write_bytes(dest.read_bytes())
            with self.assertRaisesRegex(SystemExit, "Build must increase"):
                invoke()
            dmg.write_bytes(b"changed")
            with self.assertRaisesRegex(SystemExit, "checksum mismatch"):
                invoke()
            os.chdir(previous)
