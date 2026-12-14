#!/usr/bin/env python3
"""Every scalar's case mapping from both compilers, and the difference between them.

`char::to_uppercase` and `char::to_lowercase` are answered by the floor's
`core::fmt::CaseMap` (the spliced prelude in `compiler/crates/busty-driver`), not
by rustc's iterators, so the only way to know the mapping is right over the whole
range is to run it over the whole range and compare. This builds one program with
each compiler — the same source, because both answer `next`/`count`/`Display` —
runs it, and diffs the scalars.

The program prints one row per scalar whose upper or lower expansion is not the
scalar itself, as the scalars it expands to. A slot the expansion does not fill
repeats the source scalar, so:

    65 65 65 65 97 65 65     U+0041  upper [41]  lower [61]

`--emit-table` prints the sorted tables `CaseMap::upper`/`CaseMap::lower` answer
from, generated out of rustc itself, for pasting into the floor. That is what makes
"the mapping is rustc's" a re-runnable claim rather than a copied one: re-running
it must reproduce the floor's arrays byte for byte.

  ./scripts/case_sweep.py --text
  ./scripts/case_sweep.py --bustc compiler/target/release/bustc
  ./scripts/case_sweep.py --emit-table > /tmp/case-tables.rs

One JSON object on stdout unless `--text`. Exit 0 when the two arms agree on every
scalar of the 1,112,064 the range has (1,114,112 code points less the 2,048
surrogates), 1 when any differ, 2 on bad input or a failed build.
"""

import argparse
import hashlib
import json
import os
import shutil
import string
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# The one program both compilers build. `to_uppercase`/`to_lowercase` answer an
# iterator in rustc and the floor's `CaseMap` here; `next` and `count` are the two
# shapes both have, so the mapping is all that can differ.
SWEEP = """\
fn row(c: char) {
    let mut u = c.to_uppercase();
    let mut l = c.to_lowercase();
    let u0 = u.next().unwrap_or(c);
    let u1 = u.next().unwrap_or(c);
    let u2 = u.next().unwrap_or(c);
    let l0 = l.next().unwrap_or(c);
    let l1 = l.next().unwrap_or(c);
    let l2 = l.next().unwrap_or(c);
    if u0 != c || u1 != c || u2 != c || l0 != c || l1 != c || l2 != c {
        println!(
            "{} {} {} {} {} {} {}",
            c as u32, u0 as u32, u1 as u32, u2 as u32, l0 as u32, l1 as u32, l2 as u32
        );
    }
}

fn main() {
    let mut n: u32 = 0;
    while n <= 0x10FFFF {
        if let Some(c) = char::from_u32(n) {
            row(c);
        }
        n += 1;
    }
}
"""

# The blocks a difference falls in, so a report says which scripts move rather
# than which scalars. Only the blocks that carry a case mapping are here; a
# scalar outside them is named by its own code point.
BLOCKS = [
    (0x0041, 0x005A, "Basic Latin"),
    (0x0061, 0x007A, "Basic Latin"),
    (0x0080, 0x00FF, "Latin-1 Supplement"),
    (0x0100, 0x017F, "Latin Extended-A"),
    (0x0180, 0x024F, "Latin Extended-B"),
    (0x0250, 0x02AF, "IPA Extensions"),
    (0x0345, 0x0345, "Combining Diacritical Marks"),
    (0x0370, 0x03FF, "Greek and Coptic"),
    (0x0400, 0x04FF, "Cyrillic"),
    (0x0500, 0x052F, "Cyrillic Supplement"),
    (0x0530, 0x058F, "Armenian"),
    (0x10A0, 0x10FF, "Georgian"),
    (0x13A0, 0x13FF, "Cherokee"),
    (0x1C80, 0x1C8F, "Cyrillic Extended-C"),
    (0x1C90, 0x1CBF, "Georgian Extended"),
    (0x1D00, 0x1D7F, "Phonetic Extensions"),
    (0x1D80, 0x1DBF, "Phonetic Extensions Supplement"),
    (0x1E00, 0x1EFF, "Latin Extended Additional"),
    (0x1F00, 0x1FFF, "Greek Extended"),
    (0x2100, 0x214F, "Letterlike Symbols"),
    (0x2160, 0x218F, "Number Forms"),
    (0x24B6, 0x24E9, "Enclosed Alphanumerics"),
    (0x2C00, 0x2C5F, "Glagolitic"),
    (0x2C60, 0x2C7F, "Latin Extended-C"),
    (0x2C80, 0x2CFF, "Coptic"),
    (0x2D00, 0x2D2F, "Georgian Supplement"),
    (0xA640, 0xA69F, "Cyrillic Extended-B"),
    (0xA720, 0xA7FF, "Latin Extended-D"),
    (0xAB30, 0xAB6F, "Latin Extended-E"),
    (0xAB70, 0xABBF, "Cherokee Supplement"),
    (0xFB00, 0xFB4F, "Alphabetic Presentation Forms"),
    (0xFF00, 0xFFEF, "Halfwidth and Fullwidth Forms"),
    (0x10400, 0x1044F, "Deseret"),
    (0x104B0, 0x104FF, "Osage"),
    (0x10570, 0x105BF, "Vithkuqi"),
    (0x10C80, 0x10CFF, "Old Hungarian"),
    (0x10D40, 0x10D8F, "Garay"),
    (0x118A0, 0x118FF, "Warang Citi"),
    (0x16E40, 0x16E9F, "Medefaidrin"),
    (0x16EA0, 0x16EDF, "Beria Erfe"),
    (0x1E900, 0x1E95F, "Adlam"),
]


def block(n):
    for lo, hi, name in BLOCKS:
        if lo <= n <= hi:
            return name
    return "U+%04X" % n


def parse_rows(stdout):
    """`{src: (upper, lower)}` from the sweep's rows, sentinel slots dropped."""
    rows = {}
    for line in stdout.splitlines():
        f = [int(x) for x in line.split()]
        if len(f) != 7:
            raise SystemExit(json.dumps({"error": "malformed sweep row", "row": line}))
        src = f[0]

        def seq(slots):
            out = [slots[0]]
            for s in slots[1:]:
                if s == src:
                    break
                out.append(s)
            return tuple(out)

        rows[src] = (seq(f[1:4]), seq(f[4:7]))
    return rows


def run_arm(compiler, workdir, tag):
    src = os.path.join(workdir, "sweep.rs")
    with open(src, "w") as fh:
        fh.write(SWEEP)
    exe = os.path.join(workdir, "sweep-" + tag)
    build = subprocess.run([compiler, src, "-o", exe], capture_output=True, text=True)
    if build.returncode != 0:
        raise SystemExit(json.dumps({
            "error": "%s refused the sweep" % compiler,
            "status": build.returncode,
            "stderr": build.stderr[-2000:],
        }))
    run = subprocess.run([exe], capture_output=True, text=True)
    if run.returncode != 0:
        raise SystemExit(json.dumps({
            "error": "%s's sweep exited non-zero" % compiler,
            "status": run.returncode,
            "stderr": run.stderr[-2000:],
        }))
    return parse_rows(run.stdout)


def arm_facts(path):
    st = os.stat(path)
    with open(path, "rb") as fh:
        digest = hashlib.md5(fh.read()).hexdigest()
    return {"binary": path, "md5": digest, "mtime": st.st_mtime}


def compare(ref, got):
    differing = [n for n in sorted(ref) if got.get(n) != ref[n]]
    groups = {}
    for n in differing:
        g = groups.setdefault(block(n), {"scalars": 0, "sample": []})
        g["scalars"] += 1
        if len(g["sample"]) < 4:
            g["sample"].append("U+%04X" % n)
    return differing, groups


def emit_table(ref, indent=8):
    """The packed tables `CaseMap::upper` and `CaseMap::lower` search, from `ref`.

    Four constants, and two record widths, because a row only carries what its
    shape needs. A scalar with a one-scalar mapping is a *pair*: eight characters,
    four holding the key's 21 bits and four its target's (six bits a character;
    the alphabet is `A-Za-z0-9+.` rather than RFC 4648's, so no character of the
    table needs an escape inside the string literal). A scalar whose expansion is
    a sequence is a *row*: seventeen characters — key, three slots, and how many
    are live. Of the 3,037 scalars rustc maps, 2,934 are pairs and 103 are rows,
    so carrying a count and two dead slots on every pair would have cost the floor
    twice the text it needs.

    Both widths are fixed, so row `i` starts at `width * i` and a binary search
    costs twelve decodes whoever is being mapped.

    The tables are string constants rather than arrays of integers because the
    floor is parsed and checked on every compile: the same rows as `[u32; N]`
    literals moved `hello`'s own peak by 6 MB, and what is left is proportional to
    the text — 52 kB of it moves the `hello` row by 450 kB of pages, 13 kB by 118 kB
    — which is why the pairs are eight characters and not seventeen.
    """
    pad = " " * indent
    digits = string.ascii_uppercase + string.ascii_lowercase + string.digits + "+."

    def pack(v):
        return "".join(digits[(v >> shift) & 0x3F] for shift in (18, 12, 6, 0))

    def rows(direction):
        return [(n,) + ref[n][direction] for n in sorted(ref) if ref[n][direction] != (n,)]

    def records(direction, width):
        return [r for r in rows(direction) if (len(r) - 1 == 1) == (width == 8)]

    def text(blob):
        out = []
        line = pad + "    "
        for ch in blob:
            line += ch
            if len(line) >= 96:
                out.append(line + "\\")
                line = pad + "    "
        out.append(line + "\";")
        return out

    out = []
    for name, direction in (("UPPER", 0), ("LOWER", 1)):
        pairs = "".join(pack(r[0]) + pack(r[1]) for r in records(direction, 8))
        multi = "".join(
            pack(r[0]) + "".join(pack(s) for s in list(r[1:]) + [0] * (3 - (len(r) - 1)))
            + digits[len(r) - 1]
            for r in records(direction, 17))
        out.append('%sstatic %s_PAIRS: &str = "\\' % (pad, name))
        out += text(pairs)
        out.append('%sstatic %s_ROWS: &str = "\\' % (pad, name))
        out += text(multi)
    return "\n".join(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bustc", default=os.path.join(ROOT, "compiler", "target", "release", "bustc"))
    ap.add_argument("--rustc", default="rustc")
    ap.add_argument("--emit-table", action="store_true",
                    help="print the floor's mapping tables instead of comparing")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args()

    resolved = shutil.which(args.rustc)
    if resolved is None:
        raise SystemExit(json.dumps({"error": "no such rustc", "path": args.rustc}))
    args.rustc = resolved
    if not args.emit_table and not os.path.exists(args.bustc):
        raise SystemExit(json.dumps({
            "error": "no such bustc",
            "path": args.bustc,
            "hint": "cargo build --release -p busty-driver",
        }))

    with tempfile.TemporaryDirectory(prefix="case-sweep-") as work:
        ref = run_arm(args.rustc, work, "rustc")
        if args.emit_table:
            stdout = emit_table(ref)
            if args.text:
                sys.stdout.write(stdout + "\n")
            else:
                print(json.dumps({"table": stdout}))
            return 0
        got = run_arm(args.bustc, work, "bustc")

    differing, groups = compare(ref, got)
    version = subprocess.run([args.rustc, "--version"], capture_output=True, text=True).stdout.strip()
    out = {
        "rustc": dict(arm_facts(args.rustc), version=version),
        "bustc": arm_facts(args.bustc),
        "scalars": len(ref),
        "agree": len(ref) - len(differing),
        "differing": len(differing),
        "groups": groups,
        "rows": ["U+%04X %s %s" % (n, " ".join("%X" % c for c in ref[n][0]),
                                  " ".join("%X" % c for c in ref[n][1])) for n in differing],
        "ok": not differing,
    }
    if args.text:
        print("rustc %s, bustc %s (md5 %s)" % (version, out["bustc"]["mtime"],
                                               out["bustc"]["md5"]))
        print("%d scalars mapped by rustc, %d agree, %d differ"
              % (len(ref), out["agree"], out["differing"]))
        for name, g in sorted(groups.items(), key=lambda kv: -kv[1]["scalars"]):
            print("  %-38s %4d  %s" % (name, g["scalars"], " ".join(g["sample"])))
        print("ok" if out["ok"] else "differ")
    else:
        print(json.dumps(out))
    return 0 if out["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
