#!/usr/bin/env python3
"""The crate census as a committed floor: how many crates compile, and which ones.

`scripts/tree_distance.py` measures `fixtures/distance-tree` with `RUSTC` naming
bustc. This script is the number that measurement is judged against, in the shape
this repository already uses for the conformance corpus: **a committed minimum that
can only rise, and a lane that measures the tree against it.** The count drifted three
times in one night -- 11, then 10, then 11 -- because each of those censuses was a
hand-run over whatever trunk and whatever binary was to hand, and the artifact said
which binary but nobody read it. A committed floor and a lane that reads it make the
difference between a regression and a measurement a fact about the landing.

Two numbers, published separately and named on every line, because conflating them is
how "11 of 22" came to sound like more than it is:

  compiled     crates cargo reported an artifact for. **This is the floored number.**
  consumable   of those, the crates a *dependent that also compiled* read the metadata
               of. It is smaller, it moves when a dependent refuses for its own
               reason, and it is published beside the count and not floored: a crate
               that compiles and cannot be called from a dependent is a crate that is
               not yet a unit, which is a different (and larger) defect than a crate
               that stopped compiling.

The rules, and each one is a ruling this repository already made elsewhere:

  * **The floor only rises.** `--write` refuses a measurement lower than the floor, and
    `--check` refuses a branch whose committed floor is lower than master's. The writer
    is `--write --as-writer` and nothing else, exactly as `scripts/conformance.py
    --write` is: the flag exists so that a raise is a decision somebody made, not a
    side effect of a measurement running.
  * **A crate that leaves the compiled set fails by crate name**, not by a delta in a
    total. `10 of 22` going to `9 of 22` is a sentence about a number; `serde_core
    1.0.228 compiled at the floor and does not now: it is blocked behind ...` names the
    crate, its status, and the wall it stopped at, so the landing that caused it is the
    one that reads it.
  * **No count is published from an unpinned or self-disagreeing run.** The sha comes
    from the build manifest beside the binary, the toolchain from
    `compiler/rust-toolchain.toml`, the crate versions from the tree's `Cargo.lock`,
    and the count from `--attempt-reps 2`: two attempts of one sha with fresh trees,
    fresh `CARGO_TARGET_DIR` and fresh `TMPDIR` apiece. If they disagree, the number
    belongs to the instrument's mood and not to the tree, and both `run` and `--check`
    refuse it rather than publishing it.
  * **Not in `scripts/check_derived.py`'s `MASTER_ONLY`.** That set is refused on a
    master push unless it lands with the publisher's five files, and no publisher writes
    this one -- the raise is a census a branch cannot take. So the branch rule here is
    `--check` (never lower) and the master rule is the lane (a name in the floor that
    does not compile on master fails, so a hand-raised floor reddens the trunk by name).

  ./scripts/crate_census.py run --text                  # measure, judge, print the table
  ./scripts/crate_census.py --check --artifact distance-run.json --text   # judge a measurement
  ./scripts/crate_census.py --check --text              # a branch: prove the floor did not fall
  ./scripts/crate_census.py --write --as-writer --text  # the writer: raise the floor
  ./scripts/crate_census.py --write --as-writer --repin --text  # the fixture's lock changed on purpose
  ./scripts/crate_census.py --mutate --text             # every rule proved to fail on its own mutation

Exit 0 when the floor holds, 2 when it does not (or on a refused write), 3 when the
instrument ran out of its budget, 4 when master's floor cannot be read -- the same
split `scripts/check_derived.py` uses, so a caller can tell a red tree from a broken
instrument from a shallow clone.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FLOOR_PATH = "distance/floor.json"
FLOOR = os.path.join(ROOT, FLOOR_PATH)
MEASUREMENT = os.path.join(ROOT, "distance-run.json")
CENSUS = os.path.join(ROOT, "distance-census.json")
PIN = os.path.join(ROOT, "compiler", "rust-toolchain.toml")
TREE = os.path.join(ROOT, "fixtures", "distance-tree")

# Where a census attempt may build: a directory this run created and `stage_tree`
# wipes, never a shared or cached target directory. `problems` refuses a measurement
# whose attempt built anywhere else, because a count off a warm target directory is a
# fingerprint check and not a compile.
WORK = "distance/work/"
LOCK = os.path.join(ROOT, "distance", ".census-lock")


class NoBase(Exception):
    """The revision this check needs is not in this clone."""


def take_lock():
    """One census per checkout, because `distance/work` is one directory for it.

    `stage_tree()` wipes that directory at the start of every attempt, so a second run
    started while the first is building deletes the tree the first is compiling: measured
    in this checkout, two overlapping runs left a field of 20 crates instead of 22 -- the
    two that were blocked behind a refusal were never reported -- and a count over a
    field that is short is the shape that reads as *up* after a regression. So the second
    run refuses and says which process holds it, rather than measuring a tree that is
    disappearing under it.

    A lock whose process is gone is taken over: a machine that was replaced mid-run must
    not need a person to delete a file before the next census can run.
    """
    os.makedirs(os.path.dirname(LOCK), exist_ok=True)
    for _ in range(2):
        try:
            fd = os.open(LOCK, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
        except FileExistsError:
            try:
                with open(LOCK, encoding="utf-8") as f:
                    other = int(f.read().strip() or 0)
            except (OSError, ValueError):
                other = 0
            if other:
                try:
                    os.kill(other, 0)
                except OSError:
                    pass
                else:
                    raise SystemExit(json.dumps({"error":
                        "another census is running in this checkout (pid %d) and `distance/work` is one "
                        "directory for the whole checkout: the second run wipes the trees the first is "
                        "building, which is how a field comes back short (20 crates instead of 22) and a "
                        "count reads as if it went up. Wait for it, or remove %s if that process is gone"
                        % (other, os.path.relpath(LOCK, ROOT))}))
            os.remove(LOCK)
            continue
        with os.fdopen(fd, "w") as f:
            f.write(str(os.getpid()))
        return
    raise SystemExit(json.dumps({"error": "%s could not be taken" % os.path.relpath(LOCK, ROOT)}))


def drop_lock():
    try:
        os.remove(LOCK)
    except OSError:
        pass


# ------------------------------------------------------------ reading the inputs


def load_json(path, what):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        raise SystemExit(json.dumps({"error": "%s: no such file at %s" % (what, path)}))
    except ValueError as error:
        raise SystemExit(json.dumps({"error": "%s: %s is not JSON (%s)" % (what, path, error)}))


def floor_of(data, what="the floor"):
    """A floor, validated. A floor whose count and names disagree is not a floor.

    `crates` is the list the count is about, so `compiled == len(crates)` is the one
    internal consistency a raise can get wrong by hand: a name added without the count
    moving is a floor that claims a crate it does not list, and a count moved without a
    name is a number nothing names.
    """
    problems = []
    if not isinstance(data, dict):
        raise SystemExit(json.dumps({"error": "%s: not a JSON object" % what}))
    compiled = data.get("compiled")
    crates = data.get("crates")
    if not isinstance(compiled, int) or isinstance(compiled, bool):
        problems.append("%s: `compiled` is %r and must be an integer" % (what, compiled))
    if not isinstance(crates, list) or not all(isinstance(name, str) for name in crates):
        problems.append("%s: `crates` is %r and must be a list of `name version` strings" % (what, crates))
    elif isinstance(compiled, int) and compiled != len(crates):
        problems.append(
            "%s says `compiled` is %d and lists %d crate(s): the count is the number of names it "
            "carries, so one of the two was edited without the other" % (what, compiled, len(crates)))
    total = data.get("crates_total")
    if not isinstance(total, int) or isinstance(total, bool):
        problems.append("%s: `crates_total` is %r and must be the integer number of crates the census field "
                        "held. It is required: a break in the middle of the graph takes a crate's dependents out "
                        "of the field, so the denominator is part of the number" % (what, total))
    elif isinstance(compiled, int) and total < compiled:
        problems.append("%s: `crates_total` is %d and `compiled` is %d: the field cannot be smaller than what "
                        "compiled out of it" % (what, total, compiled))
    if problems:
        raise SystemExit(json.dumps({"error": "; ".join(problems)}))
    return data


def pinned_rustc(path=PIN):
    """The toolchain `compiler/rust-toolchain.toml` pins, read rather than restated."""
    try:
        with open(path, encoding="utf-8") as f:
            for line in f:
                match = re.match(r'\s*channel\s*=\s*"([^"]+)"', line)
                if match:
                    return match.group(1)
    except OSError:
        return None
    return None


def measurement_of(data):
    """The instrument's artifact, whether it was handed to us wrapped or raw."""
    return data.get("measurement") or data


def compiled_names(measurement):
    return sorted(row["package"] for row in measurement.get("rows") or []
                  if row.get("status") == "compiled")


def consumable_names(measurement):
    """Compiled crates a compiled dependent read the metadata of -- a different count."""
    out = measurement.get("consumable") or {}
    return sorted(package for package, row in out.items() if row.get("consumable"))


# --------------------------------------------------------------- judging a run


def problems(measurement, floor, pin=None):
    """Every way a measurement fails to hold the floor. An empty list is a pass.

    Pure, so `--mutate` can feed it fictions: no compiler runs and nothing is read
    outside the two arguments.
    """
    out = []
    summary = measurement.get("summary") or {}
    determinism = measurement.get("determinism") or {}
    binary = ((measurement.get("bustc") or {}).get("commit") or {})

    reps = determinism.get("reps", 1)
    if reps > 1 and not determinism.get("agree", True):
        moved = ", ".join(
            "%s (%s)" % (row["package"], " then ".join(str(status) for status in row["statuses"]))
            for row in determinism.get("differing") or [])
        out.append(
            "the instrument disagrees with itself across %d attempts of one sha: %s compiled %s, and %s moved "
            "between them. Every attempt gets a fresh tree, `CARGO_TARGET_DIR` and `TMPDIR`, so this is a defect in "
            "the measurement, not a crate that changed -- and a count is not published from it"
            % (reps, " / ".join("%d" % count for count in determinism.get("counts") or []), "crate(s)", moved))

    if summary.get("sha") is None:
        out.append(
            "this measurement names no commit (%s). A count is comparable only with another run of the same "
            "binary, so it cannot be held against a floor written at a sha -- build with "
            "`scripts/build_manifest.py write` beside the binary"
            % (summary.get("sha_source") or "no reason recorded"))
    elif binary.get("checkout_matches") is False:
        out.append(
            "the binary was built at %s and this checkout is %s: the measurement describes the binary, and the "
            "floor is a claim about this tree"
            % (str(summary.get("sha"))[:9], str(measurement.get("master"))[:9]))

    version = str(measurement.get("rustc") or "").split()
    if pin and (len(version) < 2 or version[1] != pin):
        out.append(
            "this run measured with %r and `compiler/rust-toolchain.toml` pins %s: the reference arm is a "
            "different compiler, which is a different field and a different count"
            % (measurement.get("rustc") or "no rustc recorded", pin))

    if floor.get("jobs") is not None and measurement.get("jobs") != floor["jobs"]:
        out.append("this run used `--jobs %r` and the floor is a floor at `--jobs %r`: cargo's scheduling decides "
                   "what a blocked crate is blocked behind"
                   % (measurement.get("jobs"), floor["jobs"]))
    if floor.get("profile") is not None and measurement.get("profile") != floor["profile"]:
        out.append("this run measured `--profile %r` and the floor is a floor at `--profile %r`"
                   % (measurement.get("profile"), floor["profile"]))

    lock = (measurement.get("tree") or {}).get("lockfile_sha256")
    if floor.get("lockfile_sha256") and lock != floor["lockfile_sha256"]:
        out.append(
            "`%s`'s `Cargo.lock` is sha256 %s and the floor was written against %s: these are the same names in "
            "a different tree, so a count difference here is not a crate that stopped compiling. If the tree's "
            "lock changed on purpose, raise the floor against the new tree with `--repin`"
            % (os.path.relpath(TREE, ROOT), str(lock)[:16], str(floor["lockfile_sha256"])[:16]))

    target = (measurement.get("attempt") or {}).get("target")
    if not target or not str(target).replace(os.sep, "/").startswith(WORK):
        out.append(
            "the attempt built in %r, which is not a directory this run created under `%s`: a shared or restored "
            "target directory reports `Fresh` for crates it did not compile, so its count is not this sha's"
            % (target, WORK))

    total = (measurement.get("counts") or {}).get("crates")
    if floor.get("crates_total") and isinstance(total, int) and total < floor["crates_total"]:
        out.append(
            "this run's field is %d crates and the floor was written over %d: cargo never hands a failed "
            "crate's dependents to the compiler, so a break in the middle of the graph shrinks the denominator "
            "and a count over a smaller field is not this floor's census"
            % (total, floor["crates_total"]))

    measured = set(compiled_names(measurement))
    rows = {row["package"]: row for row in measurement.get("rows") or []}
    missing = [name for name in floor.get("crates") or [] if name not in measured]
    for name in missing:
        row = rows.get(name) or {}
        wall = row.get("first_wall") or {}
        where = ""
        if wall.get("file"):
            where = " at %s:%s" % (os.path.basename(wall["file"]), wall.get("line"))
        out.append(
            "%s compiled at the floor and does not now: it is %s%s%s"
            % (name, row.get("status") or "absent from the measurement",
               " behind %s" % str(row.get("blocked_by")).split(" ")[0] if row.get("blocked_by") else "",
               where))

    counted = (measurement.get("counts") or {}).get("compiled")
    if isinstance(counted, int) and counted < floor.get("compiled", 0) and not missing:
        # The names are the report when any are missing; this is the same fact for a
        # floor whose count and names were inconsistent, which `floor_of` refuses.
        out.append("this run compiled %d crates and the floor is %d" % (counted, floor["compiled"]))
    return out


def slack(measurement, floor):
    """Crates this run compiled that the floor does not name -- a floor left behind."""
    known = set(floor.get("crates") or [])
    return sorted(name for name in compiled_names(measurement) if name not in known)


def branch_problems(local, master):
    """What a branch's committed floor may not be: lower than master's, in a word."""
    out = []
    if local["compiled"] < master["compiled"]:
        out.append(
            "the committed floor names %d crates and master's names %d: it is a minimum that only rises, so a "
            "branch whose copy of it is lower has edited a claim about the tree rather than measured one"
            % (local["compiled"], master["compiled"]))
    named = set(local["crates"])
    for name in master["crates"]:
        if name not in named:
            # Not "left the floor": nothing was compiled to leave it. A branch behind a
            # floor-raising landing is the ordinary way this reads, and so is a real
            # regression -- so the sentence says which list a crate is in and where it is
            # missing from, and never that it stopped compiling.
            out.append("%s is present in master's list and absent from this branch's: either this branch's copy "
                       "of the floor predates a raise or a real regression is being papered over, and a census of "
                       "this head is what tells the two apart" % name)
    if local["crates_total"] < master["crates_total"]:
        out.append("the field is %s crates on this branch and %s on master: the denominator is part of the number, "
                   "and a smaller one makes the same count read as a larger fraction"
                   % (local.get("crates_total"), master["crates_total"]))
    return out


# ----------------------------------------------------------------- publishing


def headline(measurement):
    """The one line, with both counts named and every token pinned."""
    summary = measurement.get("summary") or {}
    counts = measurement.get("counts") or {}
    consumable = consumable_names(measurement)
    sha = summary.get("sha")
    return (
        "%d of %d crates compile at %s with bustc %s, %s, --profile %s --jobs %s; "
        "%d of the %d are consumable (a dependent that compiled read their metadata)"
        % (counts.get("compiled", 0), counts.get("crates", 0), str(sha)[:9] if sha else "unpinned",
           str(summary.get("bustc_md5") or "")[:8], measurement.get("rustc") or "no rustc recorded",
           measurement.get("profile"), measurement.get("jobs"),
           len(consumable), counts.get("compiled", 0)))


def verdict(measurement, floor, problems_found):
    if problems_found:
        return "floor: NOT MET, %d problem(s) above" % len(problems_found)
    extra = slack(measurement, floor)
    if extra:
        return ("floor: %d compiled in %s, met with %d crate(s) of slack (%s). Raise it from this measurement: "
                "`./scripts/crate_census.py --write --as-writer`"
                % (floor["compiled"], FLOOR_PATH, len(extra), ", ".join(extra)))
    return "floor: %d compiled in %s, met exactly" % (floor["compiled"], FLOOR_PATH)


def census_record(measurement, floor, problems_found):
    counts = measurement.get("counts") or {}
    return {
        "why": "The census's judgement: the floored `compiled` count and the crate names behind it, and the "
               "`consumable` count published beside it and not floored.",
        "line": headline(measurement),
        "compiled": counts.get("compiled", 0),
        "crates": counts.get("crates", 0),
        "compiled_names": compiled_names(measurement),
        "consumable": len(consumable_names(measurement)),
        "consumable_names": consumable_names(measurement),
        "floor": {"path": FLOOR_PATH, "compiled": floor["compiled"], "state":
                  "not met" if problems_found else ("slack" if slack(measurement, floor) else "exact")},
        "determinism": measurement.get("determinism"),
        "problems": problems_found,
        "measurement": measurement,
    }


def write(path, data):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2)
        f.write("\n")


# --------------------------------------------------------------------- modes


def instrument(args, tmp):
    """Run `scripts/tree_distance.py` and hand back what it wrote, plus its table."""
    bustc = args.bustc
    if bustc is None:
        for candidate in ("release", "debug"):
            path = os.path.join(ROOT, "compiler", "target", candidate, "bustc")
            if os.path.exists(path):
                bustc = path
                break
    if not bustc or not os.path.exists(bustc):
        raise SystemExit(json.dumps({"error": "no bustc binary; build one with `cd compiler && cargo build --release`"}))
    shutil.rmtree(tmp, ignore_errors=True)
    os.makedirs(tmp)
    env = dict(os.environ, TMPDIR=tmp, TMP=tmp, TEMP=tmp)
    # The reference arm is `rustc` from PATH, and the tree this measures is staged
    # outside `compiler/`, where rustup applies no pin -- so without this the field
    # would be measured against whatever the host calls default (a hosted image ships
    # `stable`, which moves). The pin is read from `compiler/rust-toolchain.toml` and
    # named in the child's environment, and `problems` refuses a measurement whose
    # artifact records another rustc.
    pin = pinned_rustc()
    if pin:
        env["RUSTUP_TOOLCHAIN"] = pin
    command = [sys.executable, os.path.join(ROOT, "scripts", "tree_distance.py"), "run",
               "--bustc", os.path.abspath(bustc), "--profile", args.profile, "--jobs", str(args.jobs),
               "--attempt-reps", str(args.attempt_reps), "--timeout", str(args.timeout), "--text"]
    take_lock()
    try:
        result = subprocess.run(command, cwd=ROOT, env=env, capture_output=True, text=True)
    finally:
        drop_lock()
    if not os.path.exists(MEASUREMENT):
        raise SystemExit(json.dumps({"error": "the instrument wrote no %s (exit %d): %s"
                                              % (os.path.relpath(MEASUREMENT, ROOT), result.returncode,
                                                 (result.stderr or result.stdout)[-2000:])}))
    return load_json(MEASUREMENT, "the instrument's artifact"), result.stdout, result.returncode, tmp


def run(args):
    # Before the first floor exists there is nothing to hold the measurement against,
    # and refusing here would mean the number that creates the floor could never be
    # taken. The `--write` below is what turns this measurement into one.
    floor = (floor_of(load_json(FLOOR, "the floor"), FLOOR_PATH) if os.path.exists(FLOOR)
             else {"compiled": 0, "crates": [], "profile": args.profile, "jobs": args.jobs})
    tmp = os.path.abspath(args.tmp or os.path.join(ROOT, "distance", "tmp"))
    measurement, table, code, tmp = instrument(args, tmp)
    found = problems(measurement, floor, pinned_rustc())
    lines = [headline(measurement), verdict(measurement, floor, found)]
    lines.append("instrument: %s  TMPDIR: %s  attempt target: %s"
                 % (os.path.relpath(os.path.join(ROOT, "scripts", "tree_distance.py"), ROOT), tmp,
                    (measurement.get("attempt") or {}).get("target")))
    for problem in found:
        lines.append("  - " + problem)
    text = "\n".join(lines) + "\n\n" + table.strip() + "\n"
    write(CENSUS, census_record(measurement, floor, found))
    with open(os.path.join(ROOT, "distance-census.txt"), "w", encoding="utf-8") as f:
        f.write(text)
    print(text if args.text else json.dumps(load_json(CENSUS, "the census record"), indent=2))
    if code == 3:
        return 3
    return 2 if found else 0


def master_floor(asked="origin/master"):
    """Master's floor as git holds it, and the revision it came from.

    `(ref, None)` means the revision resolves and holds no floor: the floor's first
    landing, where there is no committed claim for this branch to have lowered. Three
    candidates when the caller named none, because a pull-request checkout fetches the
    merge ref and not always the base branch: `HEAD^1` is the base tip of a merge ref,
    which is the same tree `origin/master` names in a clone that never fetched it.
    """
    candidates = [asked] if asked != "origin/master" else ["origin/master", "master", "HEAD^1"]
    for ref in candidates:
        if subprocess.run(["git", "rev-parse", "--verify", "--quiet", ref], cwd=ROOT,
                          capture_output=True).returncode != 0:
            continue
        shown = subprocess.run(["git", "show", "%s:%s" % (ref, FLOOR_PATH)], cwd=ROOT,
                               capture_output=True, text=True)
        if shown.returncode != 0:
            return ref, None
        return ref, floor_of(json.loads(shown.stdout), "%s:%s" % (ref, FLOOR_PATH))
    raise NoBase("neither %s nor a parent commit can be read: the branch check reads master's floor, so this "
                 "clone needs one of them fetched" % asked)


# Nothing is compiled on `--check` without an artifact: both floor files are committed JSON.
# The basis is a field and a printed line rather than a footnote, because the ordinary case
# -- a branch behind a floor-raising landing -- used to print a regression claim ("`anyhow`
# leaves the floor: a crate that compiled on master and does not here") that this command
# never measured, and a reader had no way to tell a comparison from a measurement.
CHECK_BASIS = "comparing committed files only, nothing was compiled"


def comparison_lines(local, master, ref, found):
    """The branch's half as a reader sees it: what was compared, then what differs."""
    return (["floor: " + CHECK_BASIS,
             "floor: %d compiled on this branch, %d on %s (%d of %d names unchanged)"
             % (local["compiled"], master["compiled"], ref,
                len(set(local["crates"]) & set(master["crates"])), len(master["crates"]))]
            + ["  - " + problem for problem in found])


def check(args):
    if args.artifact:
        floor = floor_of(load_json(FLOOR, "the floor"), FLOOR_PATH)
        measurement = measurement_of(load_json(args.artifact, "the artifact"))
        found = problems(measurement, floor, pinned_rustc())
        lines = [headline(measurement), verdict(measurement, floor, found)]
        for problem in found:
            lines.append("  - " + problem)
        print("\n".join(lines) if args.text else json.dumps(
            {"ok": not found, "basis": "the artifact named on the command line: %d crates compiled in it"
                                       % len(compiled_names(measurement)),
             "line": headline(measurement), "problems": found,
             "floor": floor["compiled"], "compiled": (measurement.get("counts") or {}).get("compiled"),
             "consumable": len(consumable_names(measurement))}, indent=2))
        return 2 if found else 0

    # No artifact: the branch's half. Nothing is measured here -- a census builds 22
    # crates and belongs on master -- so the question is only what this branch did to
    # the committed floor, read against master's copy of it through git.
    if not os.path.exists(FLOOR):
        print(json.dumps({"ok": False, "problems": ["%s is missing: the floor is a committed file, and a branch "
                                                    "that deletes it has deleted the claim rather than measured it"
                                                    % FLOOR_PATH]}))
        return 2
    local = floor_of(load_json(FLOOR, "the floor"), FLOOR_PATH)
    ref, master = master_floor(args.master_ref)
    if master is None:
        print(json.dumps({"ok": True, "branch": local["compiled"], "master": None, "problems": [],
                          "note": "%s resolves and holds no %s, so there is no committed floor this branch "
                                  "could have lowered: the first one is written by `--write --as-writer` from a "
                                  "census" % (ref, FLOOR_PATH)}))
        return 0
    found = branch_problems(local, master)
    print(json.dumps({"ok": not found, "basis": CHECK_BASIS,
                      "branch": local["compiled"], "master": master["compiled"],
                      "branch_names": len(local["crates"]), "master_names": len(master["crates"]),
                      "problems": found}, indent=2) if not args.text else
          "\n".join(comparison_lines(local, master, ref, found)))
    return 2 if found else 0


def raise_floor(args):
    """The writer: raise the floor to what this measurement says, never lower it."""
    if not args.as_writer:
        print(json.dumps({"error": "`--write` is the writer's: a raise is a decision somebody made from a "
                                   "measurement of its own, so it needs `--as-writer` beside it. Run "
                                   "`./scripts/crate_census.py --write --as-writer --artifact distance-run.json` "
                                   "from a measurement you took."}))
        return 2
    if not os.path.exists(FLOOR):
        # The first floor. Nothing is being lowered because nothing is there, and a
        # writer that refused here could never write the number the lane then reads.
        floor = {"compiled": 0, "crates": []}
    else:
        floor = floor_of(load_json(FLOOR, "the floor"), FLOOR_PATH)
    path = args.artifact or MEASUREMENT
    measurement = measurement_of(load_json(path, "the artifact"))
    pin = pinned_rustc()
    found = problems(measurement, floor, pin) if not args.repin else [
        problem for problem in problems(measurement, floor, pin)
        if "Cargo.lock" not in problem]
    if len(compiled_names(measurement)) < floor["compiled"]:
        found.append("this measurement compiles %d crates and the floor is %d: the floor only rises, so a fall is a "
                     "regression to report by name and never a floor to write"
                     % (len(compiled_names(measurement)), floor["compiled"]))
    if found:
        print(json.dumps({"ok": False, "problems": found}))
        return 2
    names = compiled_names(measurement)
    written = {
        "why": "How many crates in `fixtures/distance-tree` compile under bustc, and which. A minimum that only "
               "rises, written by `scripts/crate_census.py --write --as-writer` from a census of its own, and "
               "verified by the `census` lane on every master push. `compiled` is the number of `crates`; a crate "
               "leaving that list fails the lane by name; `crates_total` is the whole field it was counted over, "
               "because a break in the middle of the graph takes its dependents out of the census and shrinks "
               "the denominator under a count that looks like it went up. The `consumable` count the same "
               "artifact publishes is "
               "not here on purpose: it is the smaller number of crates a compiled dependent read the metadata "
               "of, it moves when a dependent refuses for its own reason, and it is published beside this floor "
               "rather than floored with it.",
        "compiled": len(names),
        "crates": names,
        "crates_total": (measurement.get("counts") or {}).get("crates"),
        "profile": measurement.get("profile"),
        "jobs": measurement.get("jobs"),
        "lockfile_sha256": (measurement.get("tree") or {}).get("lockfile_sha256"),
        "rustc": measurement.get("rustc"),
        "measured": {
            "sha": (measurement.get("summary") or {}).get("sha"),
            "bustc_md5": (measurement.get("summary") or {}).get("bustc_md5"),
            "at": measurement.get("bustc", {}).get("mtime"),
            "reps": (measurement.get("determinism") or {}).get("reps"),
        },
    }
    old = floor["compiled"]
    write(FLOOR, written)
    line = ("floor raised %d -> %d compiled (%s), written from the measurement at %s with bustc %s"
            % (old, written["compiled"], "+%d" % (written["compiled"] - old) if written["compiled"] > old else "unchanged",
               str(written["measured"]["sha"])[:9], str(written["measured"]["bustc_md5"])[:8]))
    print(line if args.text else json.dumps({"ok": True, "line": line, "floor": written}, indent=2))
    return 0


# ------------------------------------------------------------------- mutation


def mutate():
    """Each rule, proved to fail on its own mutation. No compiler runs.

    A check that cannot be made to fail is a check nobody has seen work. Every case
    here is a fiction: a real measurement with one field moved, so the rule fires on
    the field it names and nothing else.
    """
    floor = {"compiled": 2, "crates": ["alpha 1.0.0", "beta 1.0.0"], "crates_total": 3, "profile": "release",
             "jobs": 1, "lockfile_sha256": "aa" * 32}
    base = {
        "summary": {"sha": "0123456789abcdef", "short": "012345678", "bustc_md5": "cd" * 16, "sha_source": "the "
                    "build manifest beside the binary"},
        "master": "0123456789abcdef",
        "rustc": "rustc 1.96.1 (31fca3adb 2026-06-26)",
        "profile": "release",
        "jobs": 1,
        "tree": {"lockfile_sha256": "aa" * 32},
        "counts": {"crates": 3, "compiled": 2},
        "rows": [{"package": "alpha 1.0.0", "status": "compiled"},
                 {"package": "beta 1.0.0", "status": "compiled"},
                 {"package": "gamma 1.0.0", "status": "refused", "first_wall": {"file": "x/src/lib.rs", "line": 7}}],
        "consumable": {"alpha 1.0.0": {"consumable": True}, "beta 1.0.0": {"consumable": False}},
        "attempt": {"target": "distance/work/target-bustc"},
        "bustc": {"commit": {"checkout_matches": True}},
        "determinism": {"reps": 2, "agree": True, "counts": [2, 2], "differing": []},
    }

    def moved(**changes):
        import copy
        after = copy.deepcopy(base)
        for key, value in changes.items():
            if isinstance(value, dict) and isinstance(after.get(key), dict):
                after[key] = dict(after[key], **value)
            else:
                after[key] = value
        return after

    cases = []
    cases.append(("an unchanged measurement passes", [], problems(base, floor, "1.96.1")))

    one_left = moved(rows=[{"package": "alpha 1.0.0", "status": "compiled"},
                           {"package": "beta 1.0.0", "status": "blocked",
                            "blocked_by": "gamma 1.0.0", "first_wall": None},
                           {"package": "gamma 1.0.0", "status": "refused",
                            "first_wall": {"file": "signature.rs", "line": 9}}],
                     counts={"crates": 3, "compiled": 1})
    cases.append(("a crate leaving the compiled set fails by name", ["beta 1.0.0"],
                  problems(one_left, floor, "1.96.1")))

    cases.append(("an unpinned measurement has no count", ["no commit"],
                  problems(moved(summary={"sha": None, "sha_source": "no build manifest beside the binary"},
                                 bustc={"commit": {}}), floor, "1.96.1")))
    cases.append(("a binary built at another commit describes the binary", ["the binary was built at"],
                  problems(moved(bustc={"commit": {"checkout_matches": False}}), floor, "1.96.1")))
    cases.append(("a self-disagreeing run publishes nothing", ["disagrees with itself"],
                  problems(moved(determinism={"reps": 2, "agree": False, "counts": [2, 1],
                                              "differing": [{"package": "beta 1.0.0",
                                                             "statuses": ["compiled", "refused"]}]}),
                          floor, "1.96.1")))
    cases.append(("a reference arm on another rustc is another field", ["pins 1.96.1"],
                  problems(moved(rustc="rustc 1.99.0 (b940084d7 2026-09-28)"), floor, "1.96.1")))
    cases.append(("a lock that moved is not a regression", ["Cargo.lock"],
                  problems(moved(tree={"lockfile_sha256": "bb" * 32}), floor, "1.96.1")))
    cases.append(("a cached target directory is not a compile", ["not a directory this run created"],
                  problems(moved(attempt={"target": "compiler/target"}), floor, "1.96.1")))
    cases.append(("a wider job count is another field", ["--jobs 1"],
                  problems(moved(jobs=4), floor, "1.96.1")))
    cases.append(("a branch that shrank the field fails", ["denominator is part of the number"],
                  branch_problems({"compiled": 2, "crates": ["alpha 1.0.0", "beta 1.0.0"], "crates_total": 2},
                                  dict(floor, crates_total=3))))
    cases.append(("a field that shrank is not the same census", ["field is 2 crates", "denominator"],
                  problems(moved(counts={"crates": 2, "compiled": 2}),
                          dict(floor, crates_total=3), "1.96.1")))
    cases.append(("a lowered floor fails the branch rule", ["beta 1.0.0"],
                  branch_problems({"compiled": 1, "crates": ["alpha 1.0.0"], "crates_total": 3}, floor)))
    cases.append(("a lowered count alone fails the branch rule", ["only rises"],
                  branch_problems({"compiled": 1, "crates": ["alpha 1.0.0", "beta 1.0.0"], "crates_total": 3}, floor)))

    failures = 0
    for name, expected, found in cases:
        if not expected:
            if found:
                print("FAIL %s: expected a pass, got %s" % (name, found))
                failures += 1
            else:
                print("ok   %s" % name)
            continue
        if not found:
            print("FAIL %s: the rule did not fire" % name)
            failures += 1
            continue
        missed = [token for token in expected if not any(token in problem for problem in found)]
        if missed:
            print("FAIL %s: no problem named %s (it said %s)" % (name, missed, found))
            failures += 1
        else:
            print("ok   %s -> %s" % (name, found[0].split(":")[0][:98]))

    # The writer's own two refusals, and the floor's internal consistency.
    for name, call in (("--write without --as-writer refuses", lambda: raise_refusal_text()),
                       ("a floor whose count and names disagree refuses", lambda: floor_refusal_text())):
        message = call()
        if message:
            print("ok   %s -> %s" % (name, message.split("(")[0][:90]))
        else:
            print("FAIL %s: it passed" % name)
            failures += 1
    print("")
    print("%d rule(s) proved to fire, %d failure(s)" % (len(cases) + 2, failures))
    return 2 if failures else 0


def raise_refusal_text():
    try:
        import io
        import contextlib
        buffer = io.StringIO()
        with contextlib.redirect_stdout(buffer):
            code = raise_floor(argparse.Namespace(as_writer=False, artifact=None, repin=False, text=True))
        return "refused with exit %d" % code if code == 2 else ""
    except SystemExit:
        return ""


def floor_refusal_text():
    try:
        floor_of({"compiled": 3, "crates": ["a 1.0.0"]}, "the floor")
    except SystemExit:
        return "refused (the floor's count and its names disagree)"
    return ""


# ------------------------------------------------------------------------ main


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true",
                      help="hold a measurement against the floor; with no --artifact, prove this branch did not "
                           "lower it")
    mode.add_argument("--write", action="store_true", help="the writer: raise the floor from a measurement")
    mode.add_argument("--mutate", action="store_true", help="prove every rule fails on its own mutation")
    parser.add_argument("run", nargs="?", choices=["run"], help="measure the tree and judge it")
    parser.add_argument("--as-writer", action="store_true",
                        help="the scheduled writer's: required by --write, and what makes a raise a decision")
    parser.add_argument("--artifact", default=None, help="the measurement to judge or raise from")
    parser.add_argument("--bustc", default=None, help="the bustc binary to measure with")
    parser.add_argument("--profile", default="release", choices=["dev", "release"])
    parser.add_argument("--jobs", type=int, default=1)
    parser.add_argument("--attempt-reps", type=int, default=2,
                        help="attempts of one sha; the count is published only when they agree")
    parser.add_argument("--tmp", default=None, help="where the attempts' TMPDIR lives, wiped first")
    parser.add_argument("--timeout", type=int, default=3600,
                        help="seconds one attempt of the tree may take; a full census exceeds 30 minutes on CI")
    parser.add_argument("--repin", action="store_true",
                        help="the writer's, with the floor: the fixture's lock changed on purpose")
    parser.add_argument("--master-ref", default="origin/master")
    parser.add_argument("--text", action="store_true")
    args = parser.parse_args()

    if args.mutate:
        return mutate()
    if args.write:
        return raise_floor(args)
    if args.check:
        try:
            return check(args)
        except NoBase as error:
            print(json.dumps({"ok": False, "error": str(error)}))
            return 4
    if args.run or not any([args.check, args.write, args.mutate]):
        return run(args)
    parser.print_help()
    return 2


if __name__ == "__main__":
    sys.exit(main())
