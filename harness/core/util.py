"""Shared helpers: clock, JSON/JSONL io, redaction, formatting."""

import json
import os
import time


def now() -> float:
    return time.time()


def ensure_tool_path() -> list[str]:
    """rustup installs live outside PATH under some shells. Put the toolchain
    bins first so a child process resolves the same rustc this process does."""
    import glob
    candidates = [os.path.expanduser("~/.cargo/bin"), os.path.expanduser("~/.local/bin"),
                  "/usr/local/bin", "/usr/bin"]
    candidates += sorted(glob.glob(os.path.expanduser("~/.rustup/toolchains/*/bin")))
    current = os.environ.get("PATH", "").split(os.pathsep)
    added = [d for d in candidates if os.path.isdir(d) and d not in current]
    if added:
        os.environ["PATH"] = os.pathsep.join(added + current)
    return added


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