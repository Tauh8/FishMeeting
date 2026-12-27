#!/usr/bin/env python3
"""Interactive setup on the maintainer's Mac. No credentials saved to the checkout."""
import base64
from getpass import getpass
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import secrets
import shlex
import ssl
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
REPO = "Tauh8/FishMeeting"
ENV = "macos-release"
ENDPOINT = f"repos/{REPO}/environments/{ENV}"
ALLOWED = {("branch", "main"), ("tag", "desktop-v*")}


def gh(*args, data=None):
    result = subprocess.run(["gh", *args], input=data, text=True, stdout=subprocess.PIPE)
    if result.returncode:
        sys.exit(f"GitHub 操作失败，请检查 {REPO} 的管理员权限和上方提示。")
    return result.stdout.strip()


def configure_environment():
    envs = gh("api", f"repos/{REPO}/environments", "--paginate", "--jq", ".environments[].name")
    if ENV not in envs.splitlines():
        policy = {"protected_branches": False, "custom_branch_policies": True}
        gh("api", ENDPOINT, "--method", "PUT", "--input", "-",
           data=json.dumps({"deployment_branch_policy": policy}))
    current = json.loads(gh("api", ENDPOINT))
    if not (current.get("deployment_branch_policy") or {}).get("custom_branch_policies"):
        sys.exit(f"请先将 {ENV} 的部署范围设为 Selected branches and tags，再重新运行。")
    url = ENDPOINT + "/deployment-branch-policies"

    def policies():
        result = json.loads(gh("api", url + "?per_page=100"))
        if result["total_count"] > len(ALLOWED):
            sys.exit("已有其他部署范围，请先核对 macos-release 的分支和标签权限。")
        return {(item["type"], item["name"]) for item in result["branch_policies"]}

    existing = policies()
    if existing - ALLOWED:
        sys.exit("请先将 macos-release 限定到 main 分支和 desktop-v* 标签。")
    for kind, name in sorted(ALLOWED - existing):
        gh("api", url, "--method", "POST", "-f", f"name={name}", "-f", f"type={kind}")
    if policies() != ALLOWED:
        sys.exit("部署权限验证失败，未上传凭据。")


def login_certificate():
    # Only enumerate public metadata here. Match the exact identity fingerprint
    # reported by the system security tool, even if older certificates share a name.
    login = Path.home() / "Library/Keychains/login.keychain-db"
    if not login.is_file():
        return None
    result = subprocess.run(["/usr/bin/security", "find-identity", "-v", "-p", "codesigning", login],
                            capture_output=True, text=True)
    matches = re.findall(r'^\s*\d+\)\s+([A-Fa-f0-9]{40}) "(Developer ID Application: [^"]+)"',
                         result.stdout, re.M)
    if result.returncode or len(matches) != 1:
        return None
    fingerprint, name = matches[0]
    certificates = subprocess.run(["/usr/bin/security", "find-certificate", "-a", "-p",
                                    "-c", "Developer ID Application:", login],
                                   capture_output=True, text=True)
    if certificates.returncode:
        return None
    for pem in re.findall(r"-----BEGIN CERTIFICATE-----.*?-----END CERTIFICATE-----",
                          certificates.stdout, re.S):
        der = ssl.PEM_cert_to_DER_cert(pem)
        if hashlib.sha1(der, usedforsecurity=False).hexdigest().upper() == fingerprint.upper():
            return name, der
    return None


def certificate():
    local = login_certificate()
    if local:
        name, der = local
        print(f"已找到 {name}")
        print("可将这一张证书与配对私钥在内存中打包，用随机密码加密后写入 GitHub 环境机密。")
        choice = input("输入 1 使用这张证书，输入 2 拖入已有 .p12，其他输入取消  ").strip()
        if choice == "1":
            password = secrets.token_urlsafe(36)
            request = base64.b64encode(der) + b"\n" + password.encode() + b"\n"
            try:
                data = subprocess.check_output(["/usr/bin/xcrun", "swift", ROOT / "package-identity.swift"],
                                               input=request)
            except subprocess.CalledProcessError:
                sys.exit("未导出证书，已停止。下次选择 2 可使用手动导出的 .p12。")
            return certificate_values(data, password)
        if choice != "2":
            sys.exit("已取消。")
    paths = shlex.split(input("把加密的 Developer ID Application .p12 拖入这里，然后按回车\n").strip())
    if len(paths) != 1:
        sys.exit("请只选择一个 .p12 文件。")
    path = Path(paths[0]).expanduser()
    if not path.is_file() or path.suffix.lower() != ".p12" or path.stat().st_size > 36000:
        sys.exit("请从钥匙串导出单个证书及其私钥，检查 .p12 文件路径和大小。")
    password = getpass("导出 .p12 时设置的密码（输入时不显示）  ")
    if not password or len(password.encode()) > 1024:
        sys.exit("请检查 .p12 密码长度。")
    return certificate_values(path.read_bytes(), password)


def certificate_values(data, password):
    if not 0 < len(data) <= 36000:
        sys.exit("请检查证书内容和大小。")
    # Keep both the identity and its password out of process arguments and disk.
    read_fd, write_fd = os.pipe()
    try:
        with os.fdopen(write_fd, "wb") as stream:
            stream.write((password + "\n").encode())
        cert = subprocess.run(["/usr/bin/openssl", "pkcs12", "-passin", f"fd:{read_fd}",
                               "-clcerts", "-nokeys"], input=data, pass_fds=(read_fd,),
                              stdout=subprocess.PIPE)
    finally:
        os.close(read_fd)
    if cert.returncode:
        sys.exit("无法读取证书，请检查 .p12 和密码。")
    subject = subprocess.check_output(["/usr/bin/openssl", "x509", "-subject", "-noout",
                                       "-nameopt", "RFC2253"], input=cert.stdout).decode()
    team = re.search(r"\bOU=([A-Z0-9]{10})\b", subject)
    if not team or "CN=Developer ID Application:" not in subject:
        sys.exit("证书类型不符，请使用 Developer ID Application。")
    return {"MACOS_CERTIFICATE_P12": base64.b64encode(data).decode(),
            "MACOS_CERTIFICATE_PASSWORD": password, "APPLE_TEAM_ID": team[1]}


def sparkle_key():
    subprocess.run([ROOT / "prepare-sparkle.sh"], check=True)
    tool = ROOT / "target/assets/Sparkle/bin/generate_keys"
    args = [tool, "--account", "local.fishmeeting.meeting-companion"]
    expected = plistlib.loads((ROOT / "Info.plist").read_bytes())["SUPublicEDKey"]
    if subprocess.check_output([*args, "-p"], text=True).strip() != expected:
        sys.exit("本机 Sparkle 公钥与现有客户端不一致，已停止。")
    with tempfile.TemporaryDirectory(prefix="fm-setup-") as directory:
        path = Path(directory) / "sparkle.key"
        subprocess.run([*args, "-x", path], stdout=subprocess.DEVNULL, check=True)
        key = path.read_text().strip()
        if not key:
            sys.exit("未能导出原有的 Sparkle 密钥。")
        return key


def main():
    os.umask(0o077)
    os.environ["PATH"] += ":/opt/homebrew/bin:/usr/local/bin"
    os.environ["GH_HOST"] = "github.com"
    os.environ.pop("GH_DEBUG", None)
    if not sys.stdin.isatty() or os.environ.get("CI"):
        sys.exit("请在维护者 Mac 的终端里运行。")
    if not shutil.which("gh"):
        sys.exit("请先安装 GitHub CLI，可在终端执行 brew install gh。")
    if subprocess.run(["gh", "auth", "status", "--hostname", "github.com"],
                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
        subprocess.run(["gh", "auth", "login", "--hostname", "github.com", "--web",
                        "--git-protocol", "ssh", "--skip-ssh-key"], check=True)
    if gh("api", f"repos/{REPO}", "--jq", ".permissions.admin") != "true":
        sys.exit(f"请使用 {REPO} 的管理员账号。")
    print(f"即将配置 https://github.com/{REPO} 的 {ENV} 环境，仅允许 main 和 desktop-v*。")
    print("将从本机导出原有 Sparkle 更新私钥，并与证书、证书密码、团队 ID、Apple 账号和 App 专用密码一起")
    print("写入 GitHub 环境机密，替换同名值。请先确认仓库的分支和发布标签只有可信维护者能修改。")
    if input("确认配置并上传以上六项请输入 YES  ").strip() != "YES":
        return
    values = certificate()
    print("在 https://account.apple.com/ 的「登录与安全性 → App 专用密码」生成一个新密码。")
    values["APPLE_ID"] = input("Apple 开发者账号邮箱  ").strip()
    values["APPLE_APP_PASSWORD"] = getpass("App 专用密码（输入时不显示）  ").strip()
    if "@" not in values["APPLE_ID"] or not re.fullmatch(r"[A-Za-z]{4}(?:-[A-Za-z]{4}){3}", values["APPLE_APP_PASSWORD"]):
        sys.exit("请检查账号和带连字符的 App 专用密码，切勿使用 Apple 账号登录密码。")
    configure_environment()
    values["SPARKLE_PRIVATE_KEY"] = sparkle_key()
    for name, value in values.items():
        gh("secret", "set", name, "--env", ENV, "--repo", REPO, data=value)
        print(f"已配置 {name}")
    if input("现在验证签名和公证吗？不会发布新版。按回车开始，输入 n 跳过  ").strip().lower() != "n":
        gh("workflow", "run", "desktop.yml", "--repo", REPO, "--ref", "main", "-f", "test_macos_signing=true")
        print(f"已提交测试  https://github.com/{REPO}/actions/workflows/desktop.yml")


if __name__ == "__main__":
    try:
        main()
    except (EOFError, KeyboardInterrupt):
        sys.exit("已取消。")
    except (subprocess.CalledProcessError, OSError, ValueError):
        sys.exit("配置中断，请检查上方提示。修正后可重新运行。")
