"""Shared helpers: clock, JSON/JSONL io, redaction, formatting."""

import json
import os
import time


def now() -> float:
    return time.time()


CHANNEL_ORDER = {"nightly": 0, "beta": 1, "stable": 2}


def toolchain_rank(path: str) -> tuple:
    """Sort key for a rustup toolchain's `bin` directory, newest first.

    The directory is `~/.rustup/toolchains/<name>-<target>/bin` and the name is
    either a release (`1.96.1`) or a channel (`nightly`, `beta`, `stable`). A
    channel is a moving pointer to the newest of its kind, so it outranks every
    numbered release; numbered releases sort descending. Sorting these paths
    lexicographically put `1.56.0` before `1.96.1` — oldest toolchain first — so
    `busty doctor` reported rustc 1.56.0 on a box whose default is 1.96.1 and
    every command that shelled out through `busty` measured the wrong compiler.
    """
    name = os.path.basename(os.path.dirname(path.rstrip(os.sep)))
    head = name.split("-", 1)[0]
    if head in CHANNEL_ORDER:
        return (0, CHANNEL_ORDER[head], ())
    parts = tuple(-int(piece) if piece.isdigit() else 0 for piece in head.split("."))
    return (1, 0, parts)


def toolchain_bins(root: str | None = None) -> list[str]:
    """Every rustup toolchain's `bin` directory, newest first."""
    import glob
    root = root or os.path.expanduser("~/.rustup/toolchains")
    return sorted(glob.glob(os.path.join(root, "*", "bin")), key=toolchain_rank)


def ensure_tool_path() -> list[str]:
    """rustup installs live outside PATH under some shells. Put the toolchain
    bins first so a child process resolves the same rustc this process does.

    The rustup shim directory comes first because it is what a shell resolves —
    it dispatches to the default toolchain — and the toolchain directories after
    it are newest-first, so an old release installed beside a new one can never
    shadow it.
    """
    promote = [os.path.expanduser("~/.cargo/bin")] + toolchain_bins()
    fallback = [os.path.expanduser("~/.local/bin"), "/usr/local/bin", "/usr/bin"]
    current = [p for p in os.environ.get("PATH", "").split(os.pathsep) if p]
    front = [d for d in promote if os.path.isdir(d)]
    for directory in fallback:
        if os.path.isdir(directory) and directory not in current and directory not in front:
            front.append(directory)
    rest = [p for p in current if p not in front]
    os.environ["PATH"] = os.pathsep.join(front + rest)
    return [d for d in front if d not in current]


def iso(ts: float | None = None) -> str:
    ts = now() if ts is None else ts
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(ts))


def read_json(path, default=None):
    try:
        with open(path) as f:
            return json.load(f)
    except (OSError, json.JSONDecodeError):
        return default


def write_json(path, obj) -> None:
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    tmp = f"{path}.tmp"
    with open(tmp, "w") as f:
        json.dump(obj, f, indent=2)
        f.write("\n")
    os.replace(tmp, path)


def read_jsonl(path) -> list:
    try:
        with open(path) as f:
            return [json.loads(line) for line in f if line.strip()]
    except OSError:
        return []


def write_jsonl(path, rows) -> None:
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    tmp = f"{path}.tmp"
    with open(tmp, "w") as f:
        for row in rows:
            f.write(json.dumps(row, separators=(",", ":")) + "\n")
    os.replace(tmp, path)


def head(text: str, n: int = 0) -> str:
    """Captured output for a result row: elided unless asked for."""
    if not n:
        return ""
    return text if len(text) <= n else text[:n] + f"\n...[{len(text) - n} chars elided]"


def human_ms(ms: float) -> str:
    if ms >= 1000:
        return f"{ms / 1000:.2f} s"
    if ms >= 1:
        return f"{ms:.1f} ms"
    return f"{ms * 1000:.0f} us"


def human_bytes(n) -> str:
    if n is None:
        return "-"
    n = float(n)
    for unit in ("B", "KB", "MB", "GB"):
        if abs(n) < 1024 or unit == "GB":
            return f"{n:.1f} {unit}" if unit != "B" else f"{int(n)} B"
        n /= 1024


# Keys whose values never reach a result row, in case a printed number is a secret.
SENSITIVE = ("token", "secret", "password", "passwd", "api_key", "apikey", "authorization",
             "cookie", "private_key", "session")


def sensitive_keys(environ) -> list:
    return sorted(k for k in environ if any(s in k.lower() for s in SENSITIVE))


def redact(environ, names) -> dict:
    return {k: "<redacted>" for k in names if k in environ}