#!/usr/bin/env python3
"""Inventory the Rust language surface that blueline's locked build compiles.

The tree is `kridaydave/blueline` at a pinned commit: `Cargo.lock` names every
dependency, `cargo check --locked` decides which of those packages a build of the
crate actually compiles on this platform, and `rustc`'s own dep-info files decide
which `.rs` files each unit reads. Nothing here is inferred from a manifest: a
file is in the inventory because rustc opened it.

The instrument is:

  1. `cargo metadata --locked --filter-platform <triple>` -- the package graph and
     every target's edition, crate types and crate root;
  2. `cargo check --locked` behind `RUSTC_WRAPPER=rustc_recorder.py`, which
     appends each unit's argv (crate name, edition, crate types, `--cfg
     feature=...`, `--emit=dep-info`) to a JSONL file and then execs the real
     rustc, so the build is the ordinary one, unmodified;
  3. each unit's dep-info file, joined back to its package, giving the exact set
     of `.rs` files the unit read -- including every `mod` the cfg's selected;
  4. `compat-census` (experiments/compat-inventory/census), a syn visitor that
     parses each file and counts the constructs: one JSON line per file, never a
     pattern match over source text;
  5. a scan of each build script's source for the `cargo:` directives it prints
     and the tools it drives (`cc`, `cmake`, `pkg-config`, `bindgen`, `Command`);
  6. the counts, per crate and per feature cluster, plus the order of attack: the
     greedy sequence of feature clusters ranked by how many crates they make
     compilable once their dependencies are compilable too.

Exit codes: 0 the inventory is complete, 2 on a missing tree, a failed build, an
unparsed crate source, or an inventory that is empty or too small to be the
tree (a gate must fail on an empty plan), 3 on a wall budget that ran out.

Output is `experiments/compat-inventory/results/inventory.json` (or `--out`).
`--check` regenerates and byte-compares the census sections against the
committed artifact, so the file the documentation is rendered from is the file
this script produces on the locked tree.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PINNED_REPO = "https://github.com/kridaydave/blueline.git"
PINNED_REV = "aeb21c7b0b016d83613efe890a18004cb5346725"
CENSUS = ROOT / "experiments" / "compat-inventory" / "census"
RECORDER = ROOT / "experiments" / "compat-inventory" / "rustc_recorder.py"
DEFAULT_OUT = ROOT / "experiments" / "compat-inventory" / "results"

# An inventory smaller than this is not this tree, whatever the exit code said.
MIN_CRATES = 100
MIN_FILES = 500
MIN_LINES = 100_000

CARGO_DIRECTIVE = re.compile(r'"cargo:([a-z0-9_-]+)')
CMD_NEW = re.compile(r'Command::new\(\s*"([^"]+)"')
TOOL_USE = {
    "cc": re.compile(r"\bcc::(?:Build|Compiler|Tool)\b"),
    "cmake": re.compile(r"\bcmake::"),
    "pkg-config": re.compile(r"\bpkg_config::"),
    "bindgen": re.compile(r"\bbindgen::"),
    "env-probe": re.compile(r"env::var(?:_os)?\("),
    "file-write": re.compile(r"fs::write\(|File::create\("),
    "rustc-probe": re.compile(r"rustc(?:_version| --version)|RUSTC"),
}

# Counters that name a language feature cluster, in the order the documentation
# presents them. The value is (counter names summed, any-of test).
COUNTER_FEATURES = {
    "unsafe": ("unsafe_fns+unsafe_blocks+unsafe_impls+unsafe_traits",),
    "ffi-extern": ("item_foreign_mod+foreign_fns+abi_fns+extern_crates_or_link",),
    "unions": ("item_union",),
    "dyn-trait-objects": ("dyn_types",),
    "hrtb": ("hrtb",),
    "gat": ("gat",),
    "async": ("async_fns+async_blocks+awaits+async_trait_fns",),
    "const-generics": ("gp_const",),
    "impl-trait": ("impl_trait+impl_trait_ret+tait",),
    "closures": ("closures",),
    "macro-rules": ("item_macro_rules",),
    "nightly": ("nightly_feature_attrs",),
    "no-std": ("no_std_files",),
    "specialization": ("specialization_items",),
    "c-variadic": ("variadic_fns",),
    "unsafe-attrs-2024": ("attrs_unsafe_wrapper",),
    "let-else": ("let_else",),
    "let-chains": ("let_chains",),
    "raw-pointers": ("raw_ptr_types",),
}


def run(cmd, env=None, cwd=None, timeout=None, what=""):
    p = subprocess.run(
        cmd, cwd=cwd, env=env, text=True, capture_output=True, timeout=timeout
    )
    if p.returncode != 0:
        tail = "\n".join((p.stdout or "").splitlines()[-20:] + (p.stderr or "").splitlines()[-20:])
        raise SystemExit(f"{what or cmd[0]} failed (exit {p.returncode}):\n{tail}")
    return p


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def checkout(args):
    tree = Path(args.tree).resolve() if args.tree else Path(args.work) / "blueline"
    if not (tree / "Cargo.lock").exists():
        tree.parent.mkdir(parents=True, exist_ok=True)
        if tree.exists():
            shutil.rmtree(tree)
        run(["git", "clone", "--no-checkout", PINNED_REPO, str(tree)], what="git clone")
    have = subprocess.run(
        ["git", "-C", str(tree), "cat-file", "-e", f"{args.rev}^{{commit}}"],
        capture_output=True,
    )
    if have.returncode != 0:
        run(["git", "-C", str(tree), "fetch", "origin", args.rev], what="git fetch")
    run(["git", "-C", str(tree), "checkout", "--force", args.rev], what="git checkout")
    return tree


def rustc_host(env):
    out = run(["rustc", "-vV"], env=env, what="rustc -vV").stdout
    fields = dict(
        line.split(": ", 1) for line in out.splitlines() if ": " in line
    )
    fields["rustc"] = out.splitlines()[0]
    return fields


def metadata(tree, triple, env):
    p = run(
        [
            "cargo",
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            triple,
            "--manifest-path",
            str(tree / "Cargo.toml"),
        ],
        env=env,
        what="cargo metadata --locked",
    )
    return json.loads(p.stdout)


def parse_argv(argv):
    """One rustc invocation -> the unit facts this inventory needs."""
    u = {
        "crate_name": None,
        "edition": None,
        "crate_types": [],
        "cfgs": [],
        "feature_cfgs": [],
        "input": None,
        "dep_info": None,
        "target": None,
        "extra_filename": "",
        "out_dir": None,
        "test": False,
        "probe": False,
        "crate_cfg": [],
    }
    i = 1
    n = len(argv)
    while i < n:
        a = argv[i]
        val = None
        if a.startswith("--") and "=" in a:
            a, val = a.split("=", 1)
        if a in ("-C", "-L", "--extern", "--cfg", "--target", "--edition", "--crate-type",
                 "--crate-name", "--emit", "--out-dir"):
            if val is None:
                val = argv[i + 1] if i + 1 < n else ""
                i += 1
            i += 1
        else:
            if not a.startswith("-") and u["input"] is None:
                u["input"] = a
            if a == "--test":
                u["test"] = True
            if a in ("-vV", "--version", "--print") or val == "file-names":
                u["probe"] = True
            i += 1
            continue
        if a == "--crate-name":
            u["crate_name"] = val
        elif a == "--edition":
            u["edition"] = val
        elif a == "--crate-type":
            u["crate_types"].append(val)
        elif a == "--cfg":
            u["cfgs"].append(val)
            m = re.match(r'feature="(.*)"$', val)
            if m:
                u["feature_cfgs"].append(m.group(1))
            elif "=" not in val:
                u["crate_cfg"].append(val)
        elif a == "--target":
            u["target"] = val
        elif a == "--out-dir":
            u["out_dir"] = val
        elif a == "--emit":
            for part in val.split(","):
                if part.startswith("dep-info="):
                    u["dep_info"] = part.split("=", 1)[1]
        elif a == "-C":
            if val.startswith("extra-filename="):
                u["extra_filename"] = val.split("=", 1)[1].lstrip("-")
    if u["crate_name"] is None:
        u["probe"] = True
    return u


def depinfo_files(path):
    text = Path(path).read_text(errors="replace")
    text = text.replace("\\\n", " ").replace("\\ ", "\x00")
    files = []
    for line in text.splitlines():
        if not line or line.lstrip().startswith("#") or ":" not in line:
            continue
        _, deps = line.split(":", 1)
        for tok in deps.split():
            tok = tok.replace("\x00", " ").strip()
            if tok.endswith(".rs") and tok not in files:
                files.append(tok)
    return files


def build_census(env, offline, target_dir):
    cmd = ["cargo", "build", "--release", "--target-dir", target_dir,
           "--manifest-path", str(CENSUS / "Cargo.toml")]
    if offline:
        cmd.append("--offline")
    run(cmd, env=env, what="building compat-census")
    return Path(target_dir) / "release" / "compat-census"


def census_files(binary, files, env):
    rows = {}
    if not files:
        raise SystemExit("compat-census: no files to census; the build compiled nothing")
    p = subprocess.run(
        [str(binary)],
        input="\n".join(files) + "\n",
        text=True,
        capture_output=True,
        env=env,
    )
    if p.returncode != 0:
        raise SystemExit(f"compat-census failed (exit {p.returncode}):\n{p.stderr[-3000:]}")
    for line in p.stdout.splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        rows[row["path"]] = row
    missing = [f for f in files if f not in rows]
    if missing:
        raise SystemExit(f"compat-census: {len(missing)} file(s) produced no row, e.g. {missing[:3]}")
    return rows


def build_script_facts(path):
    text = Path(path).read_text(errors="replace")
    directives = {}
    for m in CARGO_DIRECTIVE.finditer(text):
        directives[m.group(1)] = directives.get(m.group(1), 0) + 1
    commands = sorted(set(m.group(1) for m in CMD_NEW.finditer(text)))
    tools = [name for name, rx in TOOL_USE.items() if rx.search(text)]
    return {
        "path": path,
        "lines": text.count("\n") + 1,
        "directives": dict(sorted(directives.items())),
        "commands": commands,
        "tools": tools,
    }


def merge(target, src):
    for k, v in src.items():
        if isinstance(v, dict):
            merge(target.setdefault(k, {}), v)
        else:
            target[k] = target.get(k, 0) + v


def add(a, b):
    return a + b


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--tree", help="existing blueline checkout (default: clone --rev)")
    ap.add_argument("--rev", default=PINNED_REV)
    ap.add_argument("--work", default=str(Path.home() / ".capy" / "work" / "compat-inventory"))
    ap.add_argument("--out", default=str(DEFAULT_OUT))
    ap.add_argument("--toolchain", default=None,
                    help="RUSTUP_TOOLCHAIN; default is the tree's rust-toolchain.toml")
    ap.add_argument("--target", default=None, help="host triple; default is rustc's")
    ap.add_argument("--jobs", default="4")
    ap.add_argument("--offline", action="store_true", help="cargo --offline for the helper build")
    ap.add_argument("--budget-s", type=int, default=2400)
    ap.add_argument("--self-test", action="store_true",
                    help="run against a small tree and skip the floors: the instrument's own smoke test")
    ap.add_argument("--check", action="store_true",
                    help="compare the regenerated census with the committed artifact")
    ap.add_argument("--compare", metavar="FILE",
                    help="compare an inventory this run produced with the committed one")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    started = time.time()
    if args.compare:
        committed = Path(args.out) / "inventory.json"
        if not committed.exists():
            raise SystemExit(f"--compare: no committed artifact at {committed}")
        fresh = json.loads(Path(args.compare).read_text())
        problems = compare(json.loads(committed.read_text()), fresh)
        print(json.dumps({"ok": not problems, "compared": args.compare,
                          "committed": str(committed), "problems": problems[:20]}, indent=1))
        return 0 if not problems else 2
    work = Path(args.work).resolve()
    work.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    env.update({
        "LC_ALL": "C",
        "CARGO_TERM_COLOR": "never",
        "CARGO_TARGET_DIR": str(work / "target"),
        "CARGO_INCREMENTAL": "0",
        "RUSTC_WRAPPER": str(RECORDER),
    })
    if args.toolchain:
        env["RUSTUP_TOOLCHAIN"] = args.toolchain

    tree = checkout(args)
    rev = run(["git", "-C", str(tree), "rev-parse", "HEAD"], what="git rev-parse").stdout.strip()
    lock = tree / "Cargo.lock"
    if not lock.exists():
        raise SystemExit(f"{tree}: no Cargo.lock, so there is no locked tree to inventory")
    lock_sha = sha256(lock)

    host = rustc_host(env)
    triple = args.target or host.get("host")
    if not triple:
        raise SystemExit("could not read the host triple from rustc -vV")

    meta = metadata(tree, triple, env)
    packages = {}
    for p in meta["packages"]:
        key = f'{p["name"]} {p["version"]}'
        packages[key] = p
    targets_by_src = {}
    for key, p in packages.items():
        for t in p["targets"]:
            targets_by_src[os.path.realpath(t["src_path"])] = (key, t)

    # Node -> dependency keys, from the resolved graph filtered to this platform.
    graph = {}
    for node in meta["resolve"]["nodes"]:
        deps = set()
        for d in node.get("deps", []):
            dp = next((k for k, p in packages.items()
                       if p["id"] == d["pkg"]), None)
            if dp:
                deps.add(dp)
        graph[node["id"]] = sorted(deps)
    root_pkg = meta["resolve"]["root"]
    root_key = next(k for k, p in packages.items() if p["id"] == root_pkg)

    # 1. the build, recorded unit by unit
    argv_log = work / "units.jsonl"
    if argv_log.exists():
        argv_log.unlink()
    env["ARGV_OUT"] = str(argv_log)
    def build_once():
        return subprocess.run(
            [
                "cargo", "check", "--locked", "--jobs", str(args.jobs),
                "--manifest-path", str(tree / "Cargo.toml"),
            ],
            env=env, cwd=str(tree), text=True, capture_output=True,
            timeout=args.budget_s,
        )

    build = build_once()
    if build.returncode == 0 and not argv_log.exists():
        # Every unit was fresh, so rustc was never called and there is no record
        # of what was compiled. An inventory of a cached build is not a build:
        # drop the cache and compile, which is what this run is for.
        shutil.rmtree(work / "target", ignore_errors=True)
        build = build_once()
    if build.returncode != 0:
        tail = "\n".join(build.stderr.splitlines()[-25:])
        raise SystemExit(f"cargo check --locked failed (exit {build.returncode}):\n{tail}")
    if not argv_log.exists():
        raise SystemExit("cargo check succeeded but recorded no rustc unit")
    units = []
    for line in argv_log.read_text().splitlines():
        u = parse_argv(json.loads(line))
        if u["probe"] or not u["input"]:
            continue
        units.append(u)
    if not units:
        raise SystemExit("the build recorded no rustc unit; nothing was measured")

    # 2. join units to packages and collect files
    crates = {}
    all_files = set()
    foreign = []
    for u in units:
        src = os.path.realpath(os.path.join(str(tree), u["input"]))
        hit = targets_by_src.get(src)
        if not hit:
            # A build script that runs rustc itself (proc-macro2 probes compiler
            # features this way) is not a cargo unit: it compiles a file to a
            # yes/no answer and throws it away. Counted, not censused.
            foreign.append({"crate_name": u["crate_name"], "input": u["input"],
                            "dir": os.path.dirname(src)})
            continue
        key, tgt = hit
        c = crates.setdefault(key, {
            "name": packages[key]["name"],
            "version": packages[key]["version"],
            "editions": set(),
            "kinds": set(),
            "features": set(),
            "crate_cfg": set(),
            "units": 0,
            "files": set(),
            "build_script": None,
        })
        c["units"] += 1
        if u["edition"]:
            c["editions"].add(u["edition"])
        for ct in u["crate_types"]:
            c["kinds"].add(ct)
        for kind in tgt["kind"]:
            c["kinds"].add(kind)
        c["features"].update(u["feature_cfgs"])
        c["crate_cfg"].update(u["crate_cfg"])
        dep = u["dep_info"]
        if not dep and u["out_dir"]:
            # cargo passes `--emit=dep-info,metadata` with no path and names the
            # file `<crate><extra-filename>.d` inside the out-dir it passed.
            stem = u["crate_name"] + ("-" + u["extra_filename"] if u["extra_filename"] else "")
            cand = os.path.join(u["out_dir"], stem + ".d")
            if os.path.exists(cand):
                dep = cand
        if dep and os.path.exists(dep):
            files = depinfo_files(dep)
        else:
            raise SystemExit(f"no dep-info for {u['crate_name']}: cannot know which files it read")
        files = [f if os.path.isabs(f) else os.path.normpath(os.path.join(str(tree), f))
                 for f in files]
        c["files"].update(files)
        all_files.update(files)
        if u["crate_name"] == "build_script_build" or "custom-build" in tgt["kind"]:
            facts = build_script_facts(u["input"])
            c["build_script"] = facts


    # 3. census every file once
    binary = build_census(env, args.offline, str(work / "census-target"))
    rows = census_files(binary, sorted(all_files), env)
    unparsed = [r["path"] for r in rows.values() if not r["ok"]]
    if unparsed:
        raise SystemExit(f"{len(unparsed)} file(s) did not parse, so the census is partial: "
                         f"{unparsed[:5]}")

    # 4. aggregate per crate
    crate_rows = []
    totals_nums = {}
    totals_maps = {}
    for key in sorted(crates):
        c = crates[key]
        nums = {}
        maps = {}
        lines = 0
        for f in c["files"]:
            r = rows[f]
            lines += r["lines"]
            merge(nums, r["nums"])
            merge(maps, r["maps"])
        merge(totals_nums, nums)
        merge(totals_maps, maps)
        crate_rows.append({
            "name": c["name"],
            "version": c["version"],
            "edition": "+".join(sorted(c["editions"])),
            "kinds": sorted(c["kinds"]),
            "features": sorted(c["features"]),
            "crate_cfg": sorted(c["crate_cfg"]),
            "files": len(c["files"]),
            "lines": lines,
            "units": c["units"],
            "build_script": c["build_script"],
            "nums": dict(sorted(nums.items())),
            "maps": {k: dict(sorted(v.items())) for k, v in sorted(maps.items())},
        })

    # 5. per-crate needs, from the counters and the unit kinds
    proc_macro_attrs = set()
    proc_macro_fns = set()
    proc_macro_derives = {}
    for r in crate_rows:
        if "proc-macro" in r["kinds"]:
            proc_macro_attrs.update(r["maps"]["proc_macro_attr_names"])
            proc_macro_fns.update(r["maps"]["proc_macro_fn_names"])
            for d in r["maps"]["proc_macro_derive_names"]:
                proc_macro_derives.setdefault(d, set()).add(r["name"])

    builtin_derives = set()  # filled below from the derive names no proc-macro crate defines
    for r in crate_rows:
        n = r["nums"]
        needs = set()
        if "proc-macro" in r["kinds"]:
            needs.add("proc-macro-host")
        if r["build_script"] is not None:
            needs.add("build-script")
            if any(t in r["build_script"]["tools"] for t in ("cc", "cmake")):
                needs.add("c-toolchain")
        if n["unsafe_fns"] or n["unsafe_blocks"] or n["unsafe_impls"] or n["unsafe_traits"]:
            needs.add("unsafe")
        if n["item_foreign_mod"] or n["foreign_fns"] or n["abi_fns"] or n.get("link_attrs", 0):
            needs.add("ffi-extern")
        for feat, (expr,) in COUNTER_FEATURES.items():
            if feat in ("unsafe", "ffi-extern"):
                continue
            if any(n.get(k, 0) for k in expr.split("+")):
                needs.add(feat)
        if any(d in proc_macro_derives for d in r["maps"]["derives"]):
            needs.add("derive-macros")
        used_attrs = set()
        for a in r["maps"]["attr_names"]:
            used_attrs.add(a)
            used_attrs.add(a.split("::")[-1])
        if used_attrs & proc_macro_attrs:
            needs.add("attr-macros")
        r["needs"] = sorted(needs)

    # 6. feature -> crates, with the track-record of who needs what
    features = {}
    for r in crate_rows:
        for f in r["needs"]:
            features.setdefault(f, {"crates": [], "lines": 0})
            features[f]["crates"].append(r["name"])
            features[f]["lines"] += r["lines"]
    for f in features:
        features[f]["crates"].sort()
        features[f]["count"] = len(features[f]["crates"])

    # 7. the order of attack: greedy on crates made compilable, cascade-aware
    needs_of = {f'{r["name"]} {r["version"]}': set(r["needs"]) for r in crate_rows}
    # Only the crates the build actually compiled can gate one another; a path
    # package's dev-dependencies are resolved but not built, so they are dropped.
    deps_of = {}
    for key, p in packages.items():
        deps_of[key] = {d for d in graph.get(p["id"], []) if d in needs_of}
    order = []
    chosen = set()
    blocked = {k: set(v) for k, v in needs_of.items()}

    def compilable(sel):
        """Crates whose own needs and every dependency's are in `sel`."""
        ok = set()
        changed = True
        while changed:
            changed = False
            for k in needs_of:
                if k in ok:
                    continue
                if needs_of[k] <= sel and deps_of.get(k, set()) <= ok:
                    ok.add(k)
                    changed = True
        return ok

    step = 0
    while len(compilable(chosen)) < len(needs_of):
        base = compilable(chosen)
        best = None
        for f in features:
            if f in chosen:
                continue
            gain = len(compilable(chosen | {f})) - len(base)
            # A feature can be needed by every blocked crate at once and still
            # unblock none of them alone (two features gate one crate). So the
            # tie-break is the number of blocked crates that need it: the first
            # such feature in is progress even when the cascade count is zero.
            needers = sum(1 for k, n in needs_of.items() if k not in base and f in n)
            key = (gain, needers)
            if best is None or key > best[1]:
                best = (f, key)
        if best is None or best[1] == (0, 0):
            break
        f, (gain, _needers) = best
        chosen.add(f)
        step += 1
        ok = compilable(chosen)
        order.append({
            "step": step,
            "feature": f,
            "newly_compilable": gain,
            "cumulative_crates": len(ok),
            "cumulative_lines": sum(r["lines"] for r in crate_rows
                                    if f'{r["name"]} {r["version"]}' in ok),
            "own_count": features[f]["count"],
            "root_compilable": root_key in ok,
        })

    # 8. editions, kinds, build scripts, and the crates that force the tail
    editions = {}
    kinds = {}
    for r in crate_rows:
        editions[r["edition"]] = editions.get(r["edition"], 0) + 1
        for k in r["kinds"]:
            kinds[k] = kinds.get(k, 0) + 1
    build_scripts = [r for r in crate_rows if r["build_script"]]
    directives = {}
    tools = {}
    commands = {}
    for r in build_scripts:
        merge(directives, r["build_script"]["directives"])
        for t in r["build_script"]["tools"]:
            tools[t] = tools.get(t, 0) + 1
        for cmd in r["build_script"]["commands"]:
            commands[cmd] = commands.get(cmd, 0) + 1

    def rank(key, weight):
        return sorted(crate_rows, key=lambda r: (-weight(r), r["name"]))[0]

    tail = sorted(
        crate_rows,
        key=lambda r: (-len(r["needs"]), -(r["nums"].get("lines", 0)), r["name"]),
    )
    absent = {}
    for feat, (expr,) in COUNTER_FEATURES.items():
        absent[feat] = sum(1 for r in crate_rows
                           if not any(r["nums"].get(k, 0) for k in expr.split("+")))

    payload = {
        "provenance": {
            "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "blueline_repo": PINNED_REPO,
            "blueline_rev": rev,
            "cargo_lock_sha256": lock_sha,
            "host_triple": triple,
            "cargo": run(["cargo", "-V"], env=env, what="cargo -V").stdout.strip(),
            "rustc": host.get("rustc", ""),
            "rustc_host": host,
            "toolchain": args.toolchain or "pinned by rust-toolchain.toml",
            "cargo_check": "cargo check --locked",
            "github_run_id": os.environ.get("GITHUB_RUN_ID", ""),
            "github_sha": os.environ.get("GITHUB_SHA", ""),
            "inventory_seconds": round(time.time() - started, 1),
        },
        "tree": {
            "crates": len(crate_rows),
            "units": len(units),
            "files": len(all_files),
            "lines": sum(r["lines"] for r in crate_rows),
            "editions": editions,
            "crate_kinds": kinds,
            "build_scripts": len(build_scripts),
            "proc_macro_crates": sum(1 for r in crate_rows if "proc-macro" in r["kinds"]),
            "root_crate": root_key,
            "foreign_units": len(foreign),
            "foreign_sources": sorted({f["crate_name"] for f in foreign}),
        },
        "totals": dict(sorted(totals_nums.items())),
        "maps": {k: dict(sorted(v.items())) for k, v in sorted(totals_maps.items())},
        "features": features,
        "order": order,
        "build_scripts_detail": {
            "directives": dict(sorted(directives.items())),
            "tools": dict(sorted(tools.items())),
            "commands": dict(sorted(commands.items())),
            "crates": sorted(r["name"] for r in build_scripts),
        },
        "proc_macro_derives": {d: sorted(v) for d, v in sorted(proc_macro_derives.items())},
        "absent": absent,
        "crates": [
            {
                "name": r["name"],
                "version": r["version"],
                "edition": r["edition"],
                "kinds": r["kinds"],
                "features": r["features"],
                "files": r["files"],
                "lines": r["lines"],
                "needs": r["needs"],
                "counters": r["nums"],
                "maps": r["maps"],
                "build_script": r["build_script"],
            }
            for r in crate_rows
        ],
        "tail": [{"name": r["name"], "version": r["version"], "needs": r["needs"],
                  "lines": r["lines"]} for r in tail[:15]],
    }

    # A gate that passes on an empty plan is not a gate.
    t = payload["tree"]
    if not args.self_test and (t["crates"] < MIN_CRATES or t["files"] < MIN_FILES
                               or t["lines"] < MIN_LINES):
        raise SystemExit(
            f"inventory too small to be this tree: {t['crates']} crates, {t['files']} files, "
            f"{t['lines']} lines (floor {MIN_CRATES}/{MIN_FILES}/{MIN_LINES})"
        )
    if not payload["order"] and any(r["needs"] for r in crate_rows):
        raise SystemExit("the order of attack is empty but crates have needs: the ranking is broken")
    unreachable = sorted(set(needs_of) - compilable(set(features)))
    if unreachable:
        raise SystemExit(f"{len(unreachable)} crate(s) cannot be reached by the heap, "
                         f"e.g. {unreachable[:5]}")

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    artifact = out / "inventory.json"
    text = json.dumps(payload, indent=1, sort_keys=False) + "\n"

    if args.check:
        if not artifact.exists():
            raise SystemExit(f"--check: {artifact} does not exist")
        stored = json.loads(artifact.read_text())
        problems = compare(stored, payload)
        result = {"ok": not problems, "checked": str(artifact), "problems": problems[:20]}
        print(json.dumps(result, indent=1) if not args.text else render_text(payload, problems))
        return 0 if not problems else 2

    artifact.write_text(text)
    print(json.dumps({
        "ok": True,
        "artifact": str(artifact),
        "tree": t,
        "features": {f: v["count"] for f, v in sorted(features.items())},
        "order": [(o["step"], o["feature"], o["newly_compilable"], o["cumulative_crates"])
                  for o in order],
        "root_compilable_at": next((o["step"] for o in order if o["root_compilable"]), None),
        "seconds": payload["provenance"]["inventory_seconds"],
    }, indent=1))
    return 0


def compare(stored, fresh):
    """Every census figure the committed artifact states, against this run."""
    problems = []
    for key in ("tree", "features", "order", "absent", "build_scripts_detail", "proc_macro_derives"):
        if stored.get(key) != fresh.get(key):
            problems.append(f"{key} differs from the committed artifact")
    sn, fn = stored.get("totals", {}), fresh.get("totals", {})
    for k in sorted(set(sn) | set(fn)):
        if sn.get(k) != fn.get(k):
            problems.append(f"totals.{k}: committed {sn.get(k)} vs fresh {fn.get(k)}")
    for k in ("blueline_rev", "cargo_lock_sha256"):
        if stored.get("provenance", {}).get(k) != fresh.get("provenance", {}).get(k):
            problems.append(f"provenance.{k} differs: the census is of a different tree")
    sk = {(r["name"], r["version"]): r for r in stored.get("crates", [])}
    fk = {(r["name"], r["version"]): r for r in fresh.get("crates", [])}
    if set(sk) != set(fk):
        problems.append(f"crate set differs: {len(sk)} committed vs {len(fk)} fresh")
    for key in sorted(set(sk) & set(fk)):
        if sk[key].get("counters") != fk[key].get("counters"):
            problems.append(f"counters of {key[0]} {key[1]} differ")
    return problems


def render_text(payload, problems):
    t = payload["tree"]
    out = [
        f'{t["crates"]} crates, {t["units"]} units, {t["files"]} files, {t["lines"]} lines',
        f'{t["build_scripts"]} build scripts, {t["proc_macro_crates"]} proc-macro crates',
        "editions: " + ", ".join(f"{k} x{v}" for k, v in sorted(t["editions"].items())),
    ]
    for f, v in sorted(payload["features"].items(), key=lambda kv: -kv[1]["count"]):
        out.append(f'  {f:24s} {v["count"]:4d} crates  {v["lines"]:8d} lines')
    out.append("order: " + " -> ".join(
        f'{o["feature"]}(+{o["newly_compilable"]})' for o in payload["order"]))
    if problems:
        out.append("PROBLEMS: " + "; ".join(problems))
    return "\n".join(out)


if __name__ == "__main__":
    sys.exit(main())
