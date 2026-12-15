"""Renames rbx-native's names to Wavey's across the tree (owner decision,
2026-12-09: "replace any mention of rbx with wavey").

Idempotent: running it twice changes nothing the second time. It is also how
an upstream sync works (D-12): take upstream into a branch, run this script
on it, then merge, so upstream's own edits arrive already renamed.

What it renames:
  * workspace crates `rbx_<name>` -> `wavey_<name>` (folders, Cargo files,
    `use` paths, `-p` flags, profile overrides);
  * upstream's command-line programs (`rbxlua`, `rbxview`, ...) -> `wavey...`;
  * the product name `RbxNative` in code -> `Wavey Studio`;
  * upstream's per-user folder names `rbx-native`, `rbx-native-local`.

What it keeps, on purpose:
  * Roblox's own file extensions (`.rbxl`, `.rbxlx`, `.rbxm`, `.rbxmx`) and
    URI schemes (`rbxasset://`, `rbxassetid://`, ...): Wavey still reads
    them; Wavey's own schemes live in `wavey_assets`;
  * attribution to rbx-native and its author (MIT), the `rbx-dom` and
    `rojo-rbx` project names, and URLs;
  * attribute names already written into users' places (`RbxNativeLayer`,
    ...), which the `.wavey` converter renames on the way in;
  * the owner's spec, `LICENSE`, `UPSTREAM.md` and vendored code.

usage: python scripts/wavey/rebrand.py [--dry-run]
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

CRATES = [
    "animation", "assets", "audit", "autorig", "binary", "bytecode", "cloud",
    "csg", "dom", "eyedropper", "figma", "import", "loren", "lua", "materials",
    "mesh", "net", "parser_cli", "permissions", "pixels", "play", "presence",
    "reflection", "sim", "studio", "tc", "terrain", "ugc", "viewer", "wasm",
    "xml",
]
PROGRAMS = ["cloud", "dump", "lua", "merge", "audit", "view", "studio"]

RULES = [
    (re.compile(r"\brbx_(" + "|".join(CRATES) + r")\b"), r"wavey_\1"),
    (re.compile(r"\brbx(" + "|".join(PROGRAMS) + r")\b"), r"wavey\1"),
    (re.compile(r"\bCARGO_BIN_EXE_rbx(" + "|".join(PROGRAMS) + r")\b"), r"CARGO_BIN_EXE_wavey\1"),
    # As a Rust name (an enum variant) it becomes `Wavey`; in text, the
    # product's name.
    (re.compile(r"(?<=::)RbxNative\b(?![A-Z_a-z])"), "Wavey"),
    (re.compile(r"(?m)^(\s*)RbxNative,"), r"\1Wavey,"),
    # A bare `"RbxNative"` string is a name the code stores (an attribute
    # prefix), not prose: it stays, so saved places keep loading.
    (re.compile(r'(?<!")\bRbxNative\b(?![A-Z_a-z])|(?<=")RbxNative(?![A-Z_a-z"])'), "Wavey Studio"),
    (re.compile(r"\brbx-native-local\b"), "wavey-local"),
    # Folder and file names in paths (`rbx-native/api_key`,
    # `config.json.rbx-native`), never the upstream repository's URL.
    (re.compile(r'(?<![\w.\-/\\])rbx-native(?=/|\\(?!"))'), "wavey"),
    (re.compile(r'(?<!chteau/)(?<=[/\\])rbx-native(?=/|\\(?!"))'), "wavey"),
    (re.compile(r"\.rbx-native\b"), ".wavey"),
    # The MCP server's registered name.
    (re.compile(r" rbx-native -- "), " wavey -- "),
    # Names built on it (`rbx-native-{hex}`, temp folders), then the product
    # in prose. Never the upstream repository (`chteau/rbx-native`) or the
    # presence wire value (an exact `"rbx-native"` in `wavey_presence`).
    (re.compile(r"(?<!chteau/)(?<![\w/])rbx-native-(?=[\w{])"), "wavey-"),
    (re.compile(r'(?<!chteau/)(?<![\w"/-])rbx-native(?![\w"-]| by chteau)'), "Wavey Studio", ("presence",)),
    # ...and where prose starts or ends a string (`"rbx-native autorig"`,
    # `"... in rbx-native"`).
    (re.compile(r'(?<=")rbx-native(?= (?!by chteau))|(?<= )rbx-native(?=")'), "Wavey Studio", ("presence",)),
    # Folder names. Not in `rbx_presence`/`wavey_presence`, where
    # "rbx-native" is a value on the wire (and in its crypto test vectors).
    (re.compile(r'"rbx-native"'), '"wavey"', ("presence",)),
]

SKIP_DIRS = {".git", "node_modules"}
# Skipped only at the top of the tree: `crates/*/src/**/target` is code.
SKIP_TOP = {"target", "vendor"}
# Wavey's own history: it names upstream paths as they were.
SKIP_PATHS = {("docs", "wavey")}
SKIP_FILES = {"Wavey_Idea.md", "LICENSE", "UPSTREAM.md", "rebrand.py", "credits.toml", "CREDITS.md", "branding.ftl"}
TEXT = {".rs", ".toml", ".md", ".yml", ".yaml", ".sh", ".ps1", ".py", ".ftl", ".json", ".luau", ".lua", ".txt", ".hbs", ".jq", ".lock", ".wgsl", ".html", ".js", ".ts", ".iss", ".cfg"}


def rewrite(text, path):
    where = path.as_posix()
    for pattern, replacement, *skip in RULES:
        if skip and any(part in where for part in skip[0]):
            continue
        text = pattern.sub(replacement, text)
    return text


def files():
    for path in ROOT.rglob("*"):
        rel = path.relative_to(ROOT)
        if any(part in SKIP_DIRS for part in rel.parts) or rel.parts[0] in SKIP_TOP or tuple(rel.parts[:2]) in SKIP_PATHS:
            continue
        if path.is_file() and (path.suffix in TEXT or path.name in {"Cargo.lock", "config.toml"}) and path.name not in SKIP_FILES:
            yield path


def main():
    dry = "--dry-run" in sys.argv
    changed = 0
    for path in files():
        try:
            # Bytes in, bytes out: line endings stay as they are.
            before = path.read_bytes().decode("utf-8")
        except UnicodeDecodeError:
            continue
        after = rewrite(before, path.relative_to(ROOT))
        if after != before:
            changed += 1
            if not dry:
                path.write_bytes(after.encode("utf-8"))
    moved = 0
    for name in CRATES:
        old, new = ROOT / "crates" / f"rbx_{name}", ROOT / "crates" / f"wavey_{name}"
        if old.exists():
            if new.exists():
                sys.exit(f"both {old} and {new} exist")
            moved += 1
            if not dry:
                old.rename(new)
    print(f"{'would change' if dry else 'changed'} {changed} files, {'would move' if dry else 'moved'} {moved} crates")


if __name__ == "__main__":
    main()
