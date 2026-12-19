#!/usr/bin/env python3
"""The manifest one build publishes, and the check every lane reads it with.

One job compiles the compiler for the gates, and every lane that only reads the
tree takes that job's artifact instead of building again. What that buys in wall
it has to pay for in trust: a lane now runs a binary it did not produce, and the
hazard is exactly the one the old in-job check named — a `bustc` that cargo
restored from a cache, or a tar from an earlier attempt, is newer than nothing and
older than the branch, and every lane downstream then reports on a tree nobody
shipped.

So the build writes a manifest beside the tree it packages:

  `head_sha`      the commit the build was made from. A lane checks out the same
                  ref, so a lane whose HEAD disagrees is not the tree this binary
                  was built from.
  `sources`       a sha256 over every build input's path and bytes, plus the
                  newest one by mtime. The digest is what a lane recomputes in its
                  own checkout: equal digests are the same source bytes, which is
                  the claim a mtime cannot make across a fresh clone (a checkout
                  writes every file now, so every source there is "newer" than the
                  binary by mtime and nothing would ever pass).
  `binaries`      each binary's sha256, size and mtime, so the lane can prove the
                  file it holds is the file that was packaged and not a partial
                  download.

`write` refuses a binary older than any source it read — the stale-binary check,
run where the build is, before anything is packaged — and records `wall_s` when the
caller measured the compile. `verify` is the lane's half: the manifest's HEAD and
source digest against this checkout, the binary's digest against the manifest, and
the recorded mtime order. `describe` is the lane's instrument rather than its check:
it prints the head, the source digest, the build's own wall and when it was built,
so a lane that judged a compiler from an older tree is visible in the log instead of
inferred from two jobs' timings compared by hand.

  ./scripts/build_manifest.py write --target compiler/target --out compiler/target/build-manifest.json \\
      --binary debug/bustc --binary release/bustc
  ./scripts/build_manifest.py verify --manifest compiler/target/build-manifest.json \\
      --target compiler/target --binary debug/bustc

Exit 0 when every check holds, 2 when one does not (naming the file and the two
values that disagree), 4 on a manifest that cannot be read or is not one.
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# What a build reads. `suffixes` is the build's own input set rather than the whole
# tree: a corpus case or a page edit moves no instruction in the binary, and a
# digest that changed with them would fail lanes for edits that cost nothing.
SOURCE_ROOT = "compiler"
SUFFIXES = (".rs", ".toml", ".lock")
SKIP = ("target",)


class ManifestError(Exception):
    """A manifest that cannot be used, told apart from a check that failed."""


def repo_path(path):
    rel = os.path.relpath(os.path.abspath(path), ROOT)
    return path if rel.startswith("..") else rel


def sources(root=SOURCE_ROOT):
    """Every build input under `compiler/`, sorted, with its bytes."""
    base = os.path.join(ROOT, root)
    found = []
    for at, dirs, files in os.walk(base):
        dirs[:] = sorted(name for name in dirs if name not in SKIP)
        for name in sorted(files):
            if not name.endswith(SUFFIXES):
                continue
            path = os.path.join(at, name)
            found.append((repo_path(path), path))
    return found


def digest_of(entries):
    """One sha256 over `path\\0bytes\\0`, in path order."""
    running = hashlib.sha256()
    for name, path in entries:
        with open(path, "rb") as f:
            body = f.read()
        running.update(name.encode("utf-8"))
        running.update(b"\0")
        running.update(body)
        running.update(b"\0")
    return running.hexdigest()


def newest(entries):
    """The newest build input by mtime, and its mtime."""
    name, path = max(entries, key=lambda entry: os.stat(entry[1]).st_mtime)
    return {"path": name, "mtime": int(os.stat(path).st_mtime)}


def head():
    result = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True)
    if result.returncode != 0:
        raise ManifestError("this checkout has no HEAD (%s): a manifest names the commit it was built from"
                            % (result.stderr or "").strip().splitlines()[0:1])
    return result.stdout.strip()


def binary_record(target, rel):
    path = os.path.join(target, rel)
    if not os.path.exists(path):
        raise ManifestError("%s holds no %s: the build this manifest describes did not produce it"
                            % (repo_path(target), rel))
    with open(path, "rb") as f:
        body = f.read()
    return {"path": rel, "sha256": hashlib.sha256(body).hexdigest(), "bytes": len(body),
            "mtime": int(os.stat(path).st_mtime)}


def write(target, out, binaries, wall=None):
    entries = sources()
    if not entries:
        raise ManifestError("%s holds no build input, so this manifest would describe nothing"
                            % SOURCE_ROOT)
    newest_source = newest(entries)
    records = [binary_record(target, rel) for rel in binaries]
    # The check the packaging step used to make on its own: a compile that actually
    # ran leaves its binary newer than every source it read, so a source newer than
    # the binary is a binary cargo restored rather than produced.
    for record in records:
        stale = [name for name, path in entries if os.stat(path).st_mtime > record["mtime"]]
        if stale:
            raise ManifestError("%s is older than %d source file(s), the newest being %s: the packaged build is a "
                                "restore and not this checkout, and every lane that took it would test a tree "
                                "nobody shipped" % (record["path"], len(stale), stale[0]))
    manifest = {
        "tool": "scripts/build_manifest.py",
        "head_sha": head(),
        "built_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        # How long the compile itself took, when the caller measured it. It is the number a
        # reader compares between two runs: a build that took a minute where its sibling took
        # six did not compile the same thing, and the wall is the only place that is visible
        # without timing a lane by hand.
        "wall_s": wall,
        "sources": {"root": SOURCE_ROOT, "files": len(entries), "sha256": digest_of(entries),
                    "newest": newest_source},
        "binaries": records,
    }
    with open(out, "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=2)
        f.write("\n")
    return manifest


def verify(manifest_path, target, binaries):
    try:
        with open(manifest_path, encoding="utf-8") as f:
            manifest = json.load(f)
    except (OSError, ValueError) as error:
        raise ManifestError("%s: %s" % (repo_path(manifest_path), error))
    if not isinstance(manifest, dict) or not isinstance(manifest.get("binaries"), list):
        raise ManifestError("%s is not a build manifest: it carries no `binaries` list"
                            % repo_path(manifest_path))
    problems = []
    here = head()
    if manifest.get("head_sha") != here:
        problems.append("this manifest was written from %s and this checkout is %s: the artifact is another tree's"
                        % (str(manifest.get("head_sha"))[:12], here[:12]))
    recorded = (manifest.get("sources") or {})
    entries = sources()
    live = digest_of(entries)
    if recorded.get("sha256") != live:
        problems.append("the manifest's sources are sha256 %s over %s files and this checkout's are %s over %d: the "
                        "binary was built from other source bytes"
                        % (str(recorded.get("sha256"))[:16], recorded.get("files"), live[:16], len(entries)))
    known = {record.get("path"): record for record in manifest["binaries"]
             if isinstance(record, dict)}
    for rel in binaries:
        record = known.get(rel)
        if record is None:
            problems.append("the manifest carries no %s: this lane asked for a binary the build did not publish"
                            % rel)
            continue
        path = os.path.join(target, rel)
        if not os.path.exists(path):
            problems.append("%s holds no %s: the artifact is incomplete" % (repo_path(target), rel))
            continue
        with open(path, "rb") as f:
            live_digest = hashlib.sha256(f.read()).hexdigest()
        if live_digest != record.get("sha256"):
            problems.append("%s is sha256 %s and the manifest packaged %s: the file in hand is not the file that "
                            "was built" % (rel, live_digest[:16], str(record.get("sha256"))[:16]))
        newest_source = (recorded.get("newest") or {}).get("mtime")
        if isinstance(newest_source, int) and isinstance(record.get("mtime"), int) \
                and record["mtime"] < newest_source:
            problems.append("%s was written before %s, the newest source the build read: this is the override binary "
                            "the stale check exists to refuse"
                            % (rel, (recorded.get("newest") or {}).get("path")))
        print("%s: sha256 %s, %d bytes, built from sources %s (%s)%s"
              % (rel, str(record.get("sha256"))[:16], record.get("bytes", 0), live[:16],
                 manifest.get("built_at"), wall_clause(manifest)))
    if problems:
        raise ManifestError("; ".join(problems))
    return manifest


def wall_clause(manifest):
    """`, compiled in N s` when the build measured it, and nothing when it did not."""
    wall = manifest.get("wall_s")
    return ", compiled in %s s" % wall if isinstance(wall, (int, float)) else ""


def describe(manifest_path, binaries):
    """Say which tree the binary a lane is about to run is a build of, and how long it took.

    The check `verify` makes answers "is this the tree I checked out"; this answers "what is
    this and when was it built", which is the question a reader has when a lane is red. A
    lane that judged an older compiler reads as an ordinary red otherwise, and the only way
    to tell used to be comparing two jobs' walls by hand.
    """
    try:
        with open(manifest_path, encoding="utf-8") as f:
            manifest = json.load(f)
    except (OSError, ValueError) as error:
        raise ManifestError("%s: %s" % (repo_path(manifest_path), error))
    if not isinstance(manifest, dict) or not isinstance(manifest.get("binaries"), list):
        raise ManifestError("%s is not a build manifest: it carries no `binaries` list"
                            % repo_path(manifest_path))
    known = {record.get("path"): record for record in manifest["binaries"] if isinstance(record, dict)}
    recorded = manifest.get("sources") or {}
    for rel in binaries:
        record = known.get(rel) or {}
        print("this lane's %s: sha256 %s, %d bytes, head %s, compiler sources %s, built %s%s"
              % (rel, str(record.get("sha256"))[:16], record.get("bytes", 0),
                 str(manifest.get("head_sha"))[:12], str(recorded.get("sha256"))[:16],
                 manifest.get("built_at"), wall_clause(manifest)))
    return manifest


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    what = ap.add_subparsers(dest="mode", required=True)
    writer = what.add_parser("write", help="record a manifest for the tree a build just packaged")
    writer.add_argument("--target", required=True, help="the build tree the binaries are relative to")
    writer.add_argument("--out", required=True, help="where to write the manifest")
    writer.add_argument("--binary", action="append", default=[], metavar="REL",
                        help="a binary in the tree to record, relative to --target (repeatable)")
    writer.add_argument("--wall", type=float, default=None, metavar="SECONDS",
                        help="how long the compile took, as the caller measured it")
    reader = what.add_parser("verify", help="hold a lane's checkout and artifact to one manifest")
    reader.add_argument("--manifest", required=True)
    reader.add_argument("--target", required=True)
    reader.add_argument("--binary", action="append", default=[], metavar="REL",
                        help="a binary this lane is about to run, relative to --target (repeatable)")
    sayer = what.add_parser("describe", help="say which tree the binary a lane runs is a build of, "
                                             "and how long the build took")
    sayer.add_argument("--manifest", required=True)
    sayer.add_argument("--binary", action="append", default=[], metavar="REL",
                       help="a binary this lane is about to run (repeatable)")
    args = ap.parse_args(argv)
    if not args.binary:
        return fail("no `--binary` was named: a manifest that records no binary proves nothing about the one "
                    "this lane runs")
    try:
        if args.mode == "write":
            manifest = write(args.target, args.out, args.binary, wall=args.wall)
            print("%s: %d sources, sha256 %s, %d binaries, head %s%s"
                  % (repo_path(args.out), manifest["sources"]["files"],
                     manifest["sources"]["sha256"][:16], len(manifest["binaries"]),
                     manifest["head_sha"][:12], wall_clause(manifest)))
            return 0
        if args.mode == "describe":
            # An instrument, not a gate: a tree with no manifest beside it is a lane that
            # cannot name its binary, which is a fact to print and not a check to fail. The
            # `::error::` annotation belongs to `verify`, which is the check; a plain line
            # keeps this out of a red lane's failure list when the lane is red for its own
            # reason.
            try:
                describe(args.manifest, args.binary)
            except ManifestError as error:
                print(str(error), file=sys.stderr)
                return 4
            return 0
        manifest = verify(args.manifest, args.target, args.binary)
        print("manifest %s verified: head %s, sources %s"
              % (repo_path(args.manifest), manifest["head_sha"][:12],
                 manifest["sources"]["sha256"][:16]))
        return 0
    except ManifestError as error:
        return fail(str(error))


def fail(message):
    print("::error::%s" % message)
    return 2


if __name__ == "__main__":
    sys.exit(main())
