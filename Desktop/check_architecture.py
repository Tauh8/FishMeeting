"""Count nonblank Rust lines (excluding standalone comments) once per source file.

Report the union, not a sum of both builds. Count entire platform modules as
native even for their shared helpers. In mixed modules count complete conditional
items and lines containing cfg! macros. Only production code gates the build.
"""
from pathlib import Path
import re
import sys
src = Path(__file__).resolve().parent / "src"
business = ("desktop", "minutes", "vocabulary", "voice", "providers", "retrieval",
            "reminders", "speech", "updates", "shared", "detection", "echo", "session")
platform = re.compile(r"\b(windows|unix|target_os|target_arch|target_family|target_env)\b")


def scope(lines, start):
    """rustfmt aligns the closing brace with the annotated item."""
    indent = len(lines[start]) - len(lines[start].lstrip())
    i = start + 1
    while i < len(lines) and (not lines[i].strip() or lines[i].lstrip().startswith("#[")):
        i += 1
    while i < len(lines):
        text = lines[i].split("//")[0].rstrip()
        if text.endswith("{"):
            break
        if text.endswith((";", ",")):
            return i + 1
        i += 1
    if i == len(lines):
        raise ValueError(f"Unknown cfg form at {start+1}")
    while i < len(lines):
        if lines[i].startswith(" " * indent + "}"):
            return i + 1
        i += 1
    raise ValueError(f"Unclosed cfg scope at {start+1}")


def counts(path):
    lines = path.read_text(encoding="utf8").splitlines()
    part = path.relative_to(src).parts[0].removesuffix(".rs")
    test_file = path.stem in ("e2e", "contract", "tests")
    native_until = test_until = native = total = tests = 0
    for i, line in enumerate(lines):
        text = line.strip()
        if not text or text.startswith("//"):
            continue
        if text.startswith(("#[cfg(test)", "#[cfg(all(test,", "#[test]", "#[tokio::test")):
            test_until = max(test_until, scope(lines, i))
        if test_file or i < test_until:
            tests += 1
            continue
        conditional = "cfg" in text and bool(platform.search(text))
        if conditional and part in business:
            sys.exit(f"Platform branch inside shared feature: {path}:{i+1}")
        if conditional and text.startswith("#[cfg("):
            native_until = max(native_until, scope(lines, i))
        total += 1
        if part == "platform" or conditional or i < native_until:
            native += 1
    return total, native, tests


if __name__ == "__main__":
    packages = sorted(src.rglob("*.rs"))
    total, native, tests = map(sum, zip(*(counts(p) for p in packages)))
    common = total - native
    print(f"Rust production lines: {common} shared / {total} total = {common/total:.2%} "
          f"({native} native, {tests} test lines excluded)")
    if common * 10 < total * 9:
        sys.exit("Less than 90% shared production code")
