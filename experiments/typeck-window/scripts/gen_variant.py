#!/usr/bin/env python3
"""One dimension of the type-checking window, changed, on the crate the map measured.

The type-checking window at 1M is 659.4 MB and no flag on 1.96.1 names what is
inside it (`experiments/frontend-1m/map.json`). This generator makes the crate
that decides the split, one dimension at a time, at a fixed item count:

  base    the repository's own tier fixture, bytes for bytes (`harness/core/fixture.py`)
  ctrl    `base` with `k` plain `u64` statements added to every `probe_*` body:
          no new types, no generic call, no trait selection -- the control for
          "one more statement" that every other knob is read against
  types   `k` statements that each instantiate a *new distinct* generic type
          (`Cell<MarkN, W>` at a fresh width): what one more interned type and
          one more monomorphised instantiation costs
  infer   `k` calls to the crate's own generic helper at types that already
          exist: what one more inference-and-substitution costs, no new type
  obl     `k` calls that select an impl through an associated-type projection:
          what one more obligation set costs at types that already exist
  loans   `base` generated with `fixture.generate(loans=False)`: every `&m` in
          the item template replaced by a by-value copy of a `Copy` marker. The
          repository's own switch (added for the MIR split), not a second
          fixture family.

Every knob but `loans` is applied by one exact, counted substitution per body:
the line `    combine(&m, t, fold4(&m, t, v))` that closes each `probe_*` body
is replaced by the knob's `k` lines plus that same line, and the generator
refuses to write a tree unless the substitution landed exactly once per body.
That is the failure `m3-typeck-residency.md` recorded: a generator that
mis-parses one body prices a crate nobody compiled.

  ./gen_variant.py --lines 100000 --knob types --k 16 --out ~/tw/types-100k

One JSON object on stdout: the tree's fingerprint, the knob, `k`, the bodies it
rewrote, and the line count before and after. Exit 2 on bad input, or when a
substitution does not land exactly once per body.
"""

import argparse
import hashlib
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, ROOT)

from harness.core import fixture  # noqa: E402

KNOBS = ("base", "pad", "ctrl", "infer", "types", "obl", "stub", "loans")

# The line every `probe_*` body ends with, before its closing brace.
ANCHOR = "    combine(&m, t, fold4(&m, t, v))\n}"

# Distinct const-generic widths for the `types` knob. Each one is a `Cell<Mark, W>`
# type that exists nowhere else in the crate, so the knob adds exactly `k`
# distinct interned types per item.
WIDTHS = [11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71,
          73, 79, 83, 89, 97, 101, 103, 107, 109, 113, 127, 131, 137, 139]

# The `stub` knob's replacement for one item's body: same signature, same callers,
# no statements. Every item, every signature and every type annotation outside the
# body survives, so the difference against `base` is what checking those bodies
# costs -- the quantity a rewrite that drops a function's state when its check
# completes is aiming at, before any per-node table is priced.
STUB = """pub fn probe_{index}(v: u64) -> u64 {{
    unimplemented!()
}}"""

# The trait the `obl` knob selects through: one associated-type projection and a
# two-bound obligation (`K: Kernel + Copy`) per call, on a type that already exists.
OBL_PRELUDE = """
pub trait Sink<K: Kernel + Copy> {
    type Out;
    fn sink(&self, k: &K) -> Self::Out;
}

impl<K: Kernel + Copy> Sink<K> for u64 {
    type Out = u64;
    #[inline]
    fn sink(&self, k: &K) -> u64 {
        k.mix(*self ^ k.seed())
    }
}

impl<K: Kernel + Copy> Sink<K> for (u64, u64) {
    type Out = u64;
    #[inline]
    fn sink(&self, k: &K) -> u64 {
        k.mix(self.0 ^ self.1 ^ k.seed())
    }
}
"""

OBL_USE = "use crate::prelude::{combine, fold4, Carrier, Cell, Kernel, Sink};"
BASE_USE = "use crate::prelude::{combine, fold4, Carrier, Cell, Kernel};"


def knob_lines(knob, k):
    """The `k` statements a knob adds to one body, one per line, as text.

    Exactly `k` lines, the last of which is the `let t = ...` rebinding that keeps
    the body's own `combine(&m, t, fold4(&m, t, v))` valid: that is what makes the
    control arm a same-size arm rather than a same-shape one.
    """
    if k < 1:
        raise SystemExit("busty: a knob needs k >= 1")
    if knob == "pad":
        # Same line count, same statements, same nodes: a comment is not a node.
        # This is the control for the crate's own growth, which the `ctrl` arm
        # would otherwise confound with its statements.
        return "".join("    // pad\n" for _ in range(k))
    if knob == "ctrl":
        head = "    let p0 = v.wrapping_add(t);"
        body = ["    let p%d = p%d.rotate_left(3) ^ v;" % (j, j - 1) for j in range(1, k - 1)]
        tail = "    let t = t ^ p%d;" % (k - 2) if k > 1 else "    let t = t ^ v;"
        lines = ([head] + body + [tail]) if k > 1 else [tail]
    elif knob == "infer":
        head = "    let p0 = fold4(&m, t, v);"
        body = ["    let p%d = fold4(&m, p%d, v);" % (j, j - 1) for j in range(1, k - 1)]
        tail = ("    let t = fold4(&m, p%d, v);" % (k - 2)) if k > 1 else "    let t = fold4(&m, t, v);"
        lines = ([head] + body + [tail]) if k > 1 else [tail]
    elif knob == "types":
        if k > len(WIDTHS):
            raise SystemExit("busty: k=%d exceeds the %d distinct widths" % (k, len(WIDTHS)))
        head = "    let p0 = Cell::<Mark{i}, %d>::filled(&m, t).total();" % WIDTHS[0]
        body = ["    let p%d = Cell::<Mark{i}, %d>::filled(&m, p%d).total();"
                % (j, WIDTHS[j], j - 1) for j in range(1, k - 1)]
        tail = ("    let t = Cell::<Mark{i}, %d>::filled(&m, p%d).total();"
                % (WIDTHS[k - 1], k - 2)) if k > 1 else \
               "    let t = Cell::<Mark{i}, %d>::filled(&m, t).total();" % WIDTHS[0]
        lines = ([head] + body + [tail]) if k > 1 else [tail]
    elif knob == "obl":
        head = "    let p0 = <u64 as Sink<Mark{i}>>::sink(&t, &m);"
        body = []
        for j in range(1, k - 1):
            pair = "(u64, u64)" if j % 2 else "u64"
            arg = "&(p%d, v)" % (j - 1) if j % 2 else "&p%d" % (j - 1)
            body.append("    let p%d = <%s as Sink<Mark{i}>>::sink(%s, &m);" % (j, pair, arg))
        if k > 1:
            pair = "(u64, u64)" if (k - 2) % 2 else "u64"
            arg = "&(p%d, v)" % (k - 2) if (k - 2) % 2 else "&p%d" % (k - 2)
            tail = "    let t = <%s as Sink<Mark{i}>>::sink(%s, &m);" % (pair, arg)
            lines = [head] + body + [tail]
        else:
            lines = ["    let t = <u64 as Sink<Mark{i}>>::sink(&t, &m);"]
    else:
        raise SystemExit("busty: knob %r adds no lines" % knob)
    if len(lines) != k:
        raise SystemExit("busty: knob %r emitted %d lines, wanted %d" % (knob, len(lines), k))
    return "\n".join(lines) + "\n"


def body_count(tree):
    """`probe_*` bodies in a generated tree: the unit every knob is injected into."""
    n = 0
    for dirpath, _dirnames, filenames in os.walk(tree):
        for name in sorted(filenames):
            if not name.endswith(".rs"):
                continue
            with open(os.path.join(dirpath, name)) as f:
                text = f.read()
            n += text.count("pub fn probe_")
    return n


def counts_of(tree):
    """What the crate contains, counted from its own text, per body and per item.

    These are the units the knob coefficients are divided by, so they are counted
    rather than assumed: `statements` is every `let` statement in a body (the
    thing the control adds one of), `generic_calls` is every call to the crate's
    generic helpers, `instantiated_types` is every distinct `Cell<MarkN, W>` the
    crate mentions, and `sink_calls` is every impl-selecting call the `obl` knob
    adds. A count here and a count in `-Zinput-stats` are two different
    instruments and both are published.
    """
    text = []
    for dirpath, _dirnames, filenames in os.walk(tree):
        for name in sorted(filenames):
            if name.endswith(".rs"):
                with open(os.path.join(dirpath, name)) as f:
                    text.append(f.read())
    body = "\n".join(text)
    bodies = body.count("pub fn probe_")
    statements = sum(1 for line in body.splitlines()
                     if line.startswith("    let ") and line.rstrip().endswith(";"))
    generic_calls = (body.count(">::filled(") + body.count(">::filled_val(")
                     + body.count(".total()") + body.count("fold4(") + body.count("fold4_val(")
                     + body.count("combine(") + body.count("combine_val("))
    inst = set(re.findall(r"Cell::<Mark\d+, \d+>", body))
    return {"bodies": bodies, "statements": statements, "generic_calls": generic_calls,
            "instantiated_types": len(inst), "sink_calls": body.count("as Sink<")}


def lines_of(tree):
    n = 0
    for dirpath, _dirnames, filenames in os.walk(tree):
        for name in filenames:
            if name.endswith(".rs"):
                with open(os.path.join(dirpath, name)) as f:
                    n += f.read().count("\n")
    return n


def apply_knob(tree, knob, k, items_per_file):
    """Rewrite every body in the tree; refuse unless each substitution lands exactly once."""
    touched = anch = 0
    for dirpath, _dirnames, filenames in os.walk(tree):
        for name in sorted(filenames):
            if not name.endswith(".rs"):
                continue
            path = os.path.join(dirpath, name)
            with open(path) as f:
                text = f.read()
            if ANCHOR not in text:
                continue
            here = text.count(ANCHOR)
            new_lines = knob_lines(knob, k)
            # Each body carries its own item index, so the lines a body gets are
            # the index's own text; walk the anchor occurrences in file order.
            out, pos, replaced = [], 0, 0
            while True:
                at = text.find(ANCHOR, pos)
                if at < 0:
                    out.append(text[pos:])
                    break
                index = _item_index(text, at)
                out.append(text[pos:at])
                out.append(new_lines.replace("Mark{i}", "Mark%d" % index))
                out.append(ANCHOR)
                pos = at + len(ANCHOR)
                replaced += 1
            if replaced != here:
                raise SystemExit("busty: %s replaced %d of %d bodies" % (path, replaced, here))
            if items_per_file and here != items_per_file:
                raise SystemExit("busty: %s holds %d bodies, expected %d"
                                 % (path, here, items_per_file))
            with open(path, "w") as f:
                f.write("".join(out))
            touched += 1
            anch += replaced
    return {"files_rewritten": touched, "bodies_rewritten": anch}


def _item_index(text, at):
    """The item ordinal of the `pub fn probe_N` whose anchor begins at `at`."""
    start = text.rfind("pub fn probe_", 0, at)
    if start < 0:
        raise SystemExit("busty: an anchor with no `probe_` before it")
    tail = text[start + len("pub fn probe_"):]
    digits = ""
    for ch in tail:
        if ch.isdigit():
            digits += ch
        else:
            break
    if not digits:
        raise SystemExit("busty: `probe_` with no index")
    return int(digits)


def stub_bodies(tree, seed):
    """Replace every `probe_*` body with `unimplemented!()`, exactly once per body."""
    template = fixture._ITEM
    replaced = 0
    for dirpath, _dirnames, filenames in os.walk(tree):
        for name in sorted(filenames):
            if not name.endswith(".rs"):
                continue
            path = os.path.join(dirpath, name)
            with open(path) as f:
                text = f.read()
            if "pub fn probe_" not in text:
                continue
            for index in range(len(text)):
                body = template.format(index=index, constant=fixture._constant(seed, index))
                if body not in text:
                    continue
                text = text.replace(body, STUB.format(index=index))
                replaced += 1
            with open(path, "w") as f:
                f.write(text)
    return replaced


def add_obl_prelude(tree):
    """The `obl` knob needs its trait in the shared prelude, so every arm has it."""
    path = os.path.join(tree, "src", "prelude.rs")
    with open(path) as f:
        text = f.read()
    with open(path, "w") as f:
        f.write(text + OBL_PRELUDE)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="gen_variant", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--lines", required=True, type=int)
    ap.add_argument("--knob", required=True, choices=KNOBS)
    ap.add_argument("--k", type=int, default=16,
                    help="lines added per body (ignored for base/loans)")
    ap.add_argument("--out", required=True)
    ap.add_argument("--leaf-items", type=int, default=8,
                    help="items per leaf module; fixtures/tiers.json's value is 8")
    args = ap.parse_args(argv)

    if args.knob in ("pad", "ctrl", "infer", "types", "obl") and args.k < 1:
        print(json.dumps({"error": "busty: --k must be >= 1 for knob %r" % args.knob}))
        return 2

    try:
        info = fixture.generate(ROOT, None, lines=args.lines, dest_dir=args.out,
                                leaf_items=args.leaf_items,
                                loans=(args.knob != "loans"))
    except SystemExit as exc:
        if isinstance(exc.code, str):
            print(json.dumps({"error": exc.code}))
            return 2
        raise

    # The `obl` knob's trait lives in the shared prelude, so it is written before
    # the line count this script is held to is taken.
    if args.knob == "obl":
        add_obl_prelude(args.out)
        _swap_use(args.out)
    before = lines_of(args.out)
    bodies = body_count(args.out)
    applied = {"files_rewritten": 0, "bodies_rewritten": 0}
    if args.knob in ("pad", "ctrl", "infer", "types", "obl"):
        applied = apply_knob(args.out, args.knob, args.k, args.leaf_items)
    elif args.knob == "stub":
        applied = {"files_rewritten": 0,
                   "bodies_rewritten": stub_bodies(args.out, info["seed"])}
        if applied["bodies_rewritten"] != bodies:
            print(json.dumps({"error": "busty: stubbed %d of %d bodies"
                              % (applied["bodies_rewritten"], bodies)}))
            return 2
    elif args.knob == "loans":
        with open(os.path.join(args.out, "src", "prelude.rs")) as f:
            if "filled_val" not in f.read():
                print(json.dumps({"error": "busty: loans=False wrote no by-value helpers"}))
                return 2
    after = lines_of(args.out)

    if args.knob in ("pad", "ctrl", "infer", "types", "obl"):
        want = before + args.k * applied["bodies_rewritten"]
        if after != want:
            print(json.dumps({"error": "busty: %d lines after, wanted %d" % (after, want)}))
            return 2

    print(json.dumps({
        "knob": args.knob, "k": args.k, "lines": after, "lines_before": before,
        "bodies": bodies, "applied": applied, "counts": counts_of(args.out),
        "tree": args.out, "sha256": tree_digest(args.out),
        "fixture_sha256": info["sha256"], "loans": info["loans"],
        "seed": info["seed"], "fanout": info["fanout"], "leaf_items": info["items"],
    }, indent=2))
    return 0


def _swap_use(tree):
    """The `obl` arms import `Sink` in every leaf that calls it."""
    n = 0
    for dirpath, _dirnames, filenames in os.walk(tree):
        for name in sorted(filenames):
            if not name.endswith(".rs"):
                continue
            path = os.path.join(dirpath, name)
            with open(path) as f:
                text = f.read()
            if BASE_USE not in text:
                continue
            with open(path, "w") as f:
                f.write(text.replace(BASE_USE, OBL_USE))
            n += 1
    return n


def tree_digest(root):
    """The identity `experiments/frontend-1m/scripts/arms.py` records for a tree.

    Same algorithm, so a knob's `base` digest can be compared to the rung digests
    in the front-end map: a different digest is a different crate.
    """
    files = []
    for dirpath, _dirnames, filenames in os.walk(root):
        for name in filenames:
            if name.endswith(".rs"):
                files.append(os.path.join(dirpath, name))
    files.sort()
    h = hashlib.sha256()
    for path in files:
        rel = "./" + os.path.relpath(path, root)
        with open(path, "rb") as fh:
            digest = hashlib.sha256(fh.read()).hexdigest()
        h.update(("%s  %s\n" % (digest, rel)).encode())
    return h.hexdigest()


if __name__ == "__main__":
    sys.exit(main())
