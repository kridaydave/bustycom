"""Where a run lives on disk. One directory per run, never overwritten.

    runs/<utc>-<slug>/
      run.json      manifest: plan, host, status, counters
      samples.jsonl one row per process run
      numbers.json  inventory, compiler phases, sizes, per-crate timings
      summary.json  per-group description and verdicts vs baseline
      report.md     written at the end even when cases failed
      artifacts/    captured stdout/stderr and generated files
      latest        symlink to the newest finished run
"""

import fcntl
import os
import re
import time

from . import util


class Store:
    def __init__(self, runs_dir: str):
        self.runs = os.path.abspath(runs_dir)
        self.root = os.path.dirname(self.runs)
        self.baselines = os.path.join(self.root, "baselines")

    def ensure(self):
        os.makedirs(self.runs, exist_ok=True)
        os.makedirs(self.baselines, exist_ok=True)

    # --- run lifecycle -------------------------------------------------

    def new_run(self, slug: str) -> "Run":
        self.ensure()
        stamp = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
        base = os.path.join(self.runs, f"{stamp}-{slug}")
        path, i = base, 1
        while os.path.exists(path):
            i += 1
            path = f"{base}-{i}"
        os.makedirs(os.path.join(path, "artifacts"))
        run = Run(path, self)
        run.samples = []
        return run

    def resolve(self, run_id: str) -> str | None:
        """Accept a run id, a prefix, a path, 'latest', or 'latest~N' (N runs back)."""
        if run_id and run_id.startswith("latest~"):
            try:
                back = int(run_id.split("~", 1)[1])
            except ValueError:
                back = 0
            runs = self.list_runs()
            return runs[back]["path"] if back < len(runs) else None
        if not run_id or run_id == "latest":
            link = os.path.join(self.runs, "latest")
            if os.path.islink(link):
                return os.path.realpath(link)
            runs = self.list_runs()
            return runs[0]["path"] if runs else None
        if os.path.isdir(run_id):
            return os.path.abspath(run_id)
        cand = os.path.join(self.runs, run_id)
        if os.path.isdir(cand):
            return cand
        matches = [r["path"] for r in self.list_runs() if os.path.basename(r["path"]).startswith(run_id)]
        return matches[0] if len(matches) == 1 else None

    def load(self, run_id: str) -> "Run":
        path = self.resolve(run_id)
        if not path:
            raise SystemExit(f"busty: no run matches {run_id!r} under {self.runs}")
        run = Run(path, self)
        run.samples = util.read_jsonl(os.path.join(path, "samples.jsonl"))
        return run

    def list_runs(self) -> list[dict]:
        if not os.path.isdir(self.runs):
            return []
        out = []
        for name in sorted(os.listdir(self.runs), reverse=True):
            path = os.path.join(self.runs, name)
            if name == "latest" or not os.path.isdir(path):
                continue
            meta = util.read_json(os.path.join(path, "run.json"), {})
            out.append({"run": name, "path": path, "status": meta.get("status"),
                        "plan": meta.get("plan"), "started": meta.get("started")})
        return out

    # --- baselines ------------------------------------------------------

    def save_baseline(self, name: str, payload: dict) -> str:
        self.ensure()
        path = os.path.join(self.baselines, f"{slugify(name)}.json")
        util.write_json(path, payload)
        return path

    def load_baseline(self, name: str) -> dict | None:
        return util.read_json(os.path.join(self.baselines, f"{slugify(name)}.json"))


class Run:
    """A live or loaded run directory."""

    def __init__(self, path: str, store: Store):
        self.path, self.store = path, store
        self.samples: list[dict] = []
        self.meta: dict = {}
        self._lock = None

    @property
    def name(self) -> str:
        return os.path.basename(self.path)

    def p(self, *parts) -> str:
        return os.path.join(self.path, *parts)

    def lock(self):
        """One measuring run at a time per store; a second waits or refuses."""
        fd = os.open(self.p("run.lock"), os.O_WRONLY | os.O_CREAT, 0o600)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            os.close(fd)
            raise SystemExit(f"busty: another run holds {self.path}")
        self._lock = fd

    def add_sample(self, row: dict):
        self.samples.append(row)
        with open(self.p("samples.jsonl"), "a") as f:
            import json
            f.write(json.dumps(row, separators=(",", ":")) + "\n")

    def artifact(self, rel: str, data, mode: str = "w"):
        path = self.p("artifacts", rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        if isinstance(data, bytes):
            with open(path, "wb") as f:
                f.write(data)
        else:
            with open(path, mode) as f:
                f.write(data)
        return path

    def write_meta(self):
        util.write_json(self.p("run.json"), self.meta)

    def finish(self):
        self.write_meta()
        link = os.path.join(self.store.runs, "latest")
        try:
            if os.path.islink(link) or os.path.exists(link):
                os.unlink(link)
            os.symlink(self.path, link)
        except OSError:
            pass
        if self._lock is not None:
            os.close(self._lock)
            self._lock = None


def slugify(text: str) -> str:
    s = re.sub(r"[^a-z0-9]+", "-", (text or "run").lower()).strip("-")
    return (s or "run")[:48]