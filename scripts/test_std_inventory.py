#!/usr/bin/env python3
"""Tests that scripts/std_inventory/analyze.py's gates fail when they must.

Three properties, the ones a report-rendering gate can get wrong:

  * a page rendered from a fixture matches itself under --check;
  * editing one published number makes --check exit 2 (the gate has teeth);
  * an inventory with no crate in the census exits 2 (a gate must fail on an
    empty plan, never pass a page rendered from nothing).

The fixture is synthetic and small on purpose: it is above the script's own
"too small to be this tree" floor (100 items, 10 crates) and nothing else.
"""
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ANALYZE = os.path.join(HERE, "std_inventory", "analyze.py")
EXTRACT = os.path.join(HERE, "std_inventory", "extract.py")
TEMPLATE = os.path.join(HERE, "std_inventory", "template.md")


def load_extract():
    spec = importlib.util.spec_from_file_location("std_inventory_extract", EXTRACT)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod

CRATES = 12
PER = 10


def fixture(root):
    counts, census = {}, {"crates": [], "provenance": {}}
    for c in range(CRATES):
        name = f"crate{c}"
        items = {f"std::mem::f{c}_{i}": 2 for i in range(PER)}
        counts[f"{name}-1.0.0"] = {
            "files": 1, "lines": 100, "items": items, "imports": {},
            "names": {"Clone": 1}, "methods": {"clone": 1},
            "question_marks": 0, "for_loops": 0,
        }
        census["crates"].append({"name": name, "version": "1.0.0", "lines": 100,
                                 "features": []})
    counts["blueline"] = {
        "files": 1, "lines": 100, "items": {"std::io::Read": 3}, "imports": {},
        "names": {"Clone": 2}, "methods": {"read_to_end": 1},
        "question_marks": 1, "for_loops": 0,
    }
    census["crates"].append({"name": "blueline", "version": "0.4.0", "lines": 100,
                             "features": []})
    lock = "".join(f'[[package]]\nname = "{c["name"]}"\nversion = "{c["version"]}"\n'
                   for c in census["crates"])
    for fname, obj in (("counts.json", counts), ("counts-unfiltered.json", counts),
                       ("census.json", census)):
        with open(os.path.join(root, fname), "w") as f:
            json.dump(obj, f)
    with open(os.path.join(root, "Cargo.lock"), "w") as f:
        f.write(lock)
    return (os.path.join(root, "counts.json"), os.path.join(root, "census.json"),
            os.path.join(root, "Cargo.lock"))


def run(root, counts, census, lock, report, check, unfiltered=None):
    cmd = [sys.executable, ANALYZE, "--counts", counts, "--census", census,
           "--lock", lock, "--template", TEMPLATE, "--out",
           os.path.join(root, "summary.json"), "--report", report]
    if unfiltered is None:
        unfiltered = os.path.join(os.path.dirname(counts), "counts-unfiltered.json")
    if os.path.exists(unfiltered):
        cmd += ["--unfiltered", unfiltered]
    if check:
        cmd.append("--check")
    return subprocess.run(cmd, capture_output=True, text=True)


class Gates(unittest.TestCase):
    def test_render_then_check_passes(self):
        with tempfile.TemporaryDirectory() as root:
            counts, census, lock = fixture(root)
            report = os.path.join(root, "report.md")
            p = run(root, counts, census, lock, report, False)
            self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
            with open(report) as f:
                page = f.read()
            self.assertIn(f"| distinct std paths | {CRATES * PER + 1} |", page)
            q = run(root, counts, census, lock, report, True)
            self.assertEqual(q.returncode, 0, q.stdout + q.stderr)

    def test_edited_number_fails_check(self):
        with tempfile.TemporaryDirectory() as root:
            counts, census, lock = fixture(root)
            report = os.path.join(root, "report.md")
            self.assertEqual(run(root, counts, census, lock, report, False).returncode, 0)
            with open(report) as f:
                page = f.read()
            total = CRATES * PER + 1
            with open(report, "w") as f:
                f.write(page.replace(f"| distinct std paths | {total} |",
                                                     f"| distinct std paths | {total + 1} |"))
            q = run(root, counts, census, lock, report, True)
            self.assertEqual(q.returncode, 2, q.stdout + q.stderr)
            self.assertIn("drifted", q.stdout)

    def test_check_without_a_report_fails(self):
        with tempfile.TemporaryDirectory() as root:
            fixture(root)
            p = subprocess.run([sys.executable, ANALYZE, "--counts",
                                os.path.join(root, "counts.json"), "--census",
                                os.path.join(root, "census.json"), "--lock",
                                os.path.join(root, "Cargo.lock"), "--template", TEMPLATE,
                                "--out", os.path.join(root, "s.json"), "--check"],
                               capture_output=True, text=True)
            self.assertEqual(p.returncode, 2, p.stdout + p.stderr)

    def test_report_without_the_unfiltered_pass_fails(self):
        with tempfile.TemporaryDirectory() as root:
            counts, census, lock = fixture(root)
            p = run(root, counts, census, lock, os.path.join(root, "r.md"), False,
                    unfiltered=os.path.join(root, "nope.json"))
            self.assertEqual(p.returncode, 2, p.stdout + p.stderr)
            self.assertIn("--unfiltered", p.stdout)

    def test_a_matching_but_small_inventory_fails(self):
        # every count here is consistent with the census, so only the size floor
        # can reject it; that is the guard a gutted tree must trip.
        with tempfile.TemporaryDirectory() as root:
            counts, census, lock = fixture(root)
            with open(counts) as f:
                small = json.load(f)
            keep = [k for k in small if k == "blueline"] + [k for k in small if k != "blueline"][:2]
            small = {k: small[k] for k in keep}
            for k, v in small.items():
                if k != "blueline":
                    v["items"] = {"std::mem::tiny": 1}
            with open(counts, "w") as f:
                json.dump(small, f)
            with open(os.path.join(root, "counts-unfiltered.json"), "w") as f:
                json.dump(small, f)
            p = run(root, counts, census, lock, os.path.join(root, "r.md"), False)
            self.assertEqual(p.returncode, 2, p.stdout + p.stderr)
            self.assertIn("too small", p.stdout)

    def test_empty_inventory_fails(self):
        with tempfile.TemporaryDirectory() as root:
            counts, census, lock = fixture(root)
            with open(counts, "w") as f:
                json.dump({"unrelated-9.9.9": {"files": 1, "lines": 1, "items": {},
                                              "imports": {}, "names": {}, "methods": {},
                                              "question_marks": 0, "for_loops": 0}}, f)
            p = run(root, counts, census, lock, os.path.join(root, "report.md"), False)
            self.assertEqual(p.returncode, 2, p.stdout + p.stderr)


class Extractor(unittest.TestCase):
    """The three ways a path census goes wrong quietly, each pinned to a case."""

    def package(self, root, files):
        os.makedirs(os.path.join(root, "src"), exist_ok=True)
        for name, text in files.items():
            path = os.path.join(root, name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w") as f:
                f.write(text)
        return root

    def scan(self, files):
        ex = load_extract()
        with tempfile.TemporaryDirectory() as root:
            self.package(root, files)
            return ex.one((root, set())), ex

    def test_cfg_with_a_value_is_evaluated(self):
        # A predicate like target_arch = "aarch64" is a string: blanking the text
        # before evaluating it turns the predicate into `target_arch =`, which an
        # evaluator can only treat as "keep", and the whole filter goes inert.
        out, _ = self.scan({"src/lib.rs": (
            '#[cfg(target_arch = "aarch64")]\n'
            'mod neon { pub fn a() { let _ = core::arch::aarch64::vreinterpretq(); } }\n'
            '#[cfg(target_os = "linux")]\n'
            'mod lin { pub fn b() { let _ = std::fs::File::open("x"); } }\n'
            '#[cfg(test)]\n'
            'mod t { pub fn c() { let _ = std::fs::write("x", b""); } }\n')})
        self.assertIn("std::fs::File", out["items"])
        self.assertNotIn("core::arch::aarch64::vreinterpretq", out["items"])
        self.assertNotIn("std::fs::write", out["items"])

    def test_path_attribute_does_not_leak_to_the_next_mod(self):
        # a plain mod after a routed one must read its own file, not the routed
        # one's: the attribute stack ends at the first real token.
        out, _ = self.scan({
            "src/lib.rs": ('#[path = "elsewhere.rs"]\nmod routed;\nmod plain;\n'),
            "src/elsewhere.rs": "pub fn a() { let _ = std::fs::File::open(\"x\"); }\n",
            "src/plain.rs": "pub fn b() { let _ = std::fs::read(\"y\"); }\n",
        })
        self.assertEqual(out["files"], 3)
        self.assertEqual(sorted(out["items"]), ["std::fs::File", "std::fs::read"])

    def test_a_cfg_predicate_nests_calls(self):
        # not(any(a, b)) must evaluate, not raise and fall back to keep
        out, _ = self.scan({"src/lib.rs": (
            '#[cfg(not(any(target_os = "windows", target_os = "macos")))]\n'
            'mod keep { pub fn a() { let _ = std::fs::read("x"); } }\n'
            '#[cfg(not(all(unix, any(target_os = "windows", target_os = "linux"))))]\n'
            'mod drop { pub fn b() { let _ = std::fs::write("x", b""); } }\n')})
        self.assertEqual(sorted(out["items"]), ["std::fs::read"])

    def test_a_cfg_attr_route_reads_every_undecidable_branch(self):
        # a build script's own cfg (neither true nor false here) must not lose the
        # module: the attribute span bounds the match, and both branches are read.
        out, _ = self.scan({
            "src/lib.rs": ('#[cfg_attr(linux_raw, path = "raw/backend.rs")]\n'
                           '#[cfg_attr(libc, path = "libc/backend.rs")]\n'
                           'mod backend;\n'),
            "src/raw/backend.rs": "pub fn a() { let _ = std::fs::File::open(\"x\"); }\n",
            "src/libc/backend.rs": "pub fn b() { let _ = std::fs::read(\"y\"); }\n",
        })
        self.assertEqual(out["files"], 3)
        self.assertEqual(sorted(out["items"]), ["std::fs::File", "std::fs::read"])

    def test_nested_use_trees_expand(self):
        out, _ = self.scan({"src/lib.rs": "use core::fmt::{self, Debug, Formatter};\n"})
        self.assertEqual(sorted(out["imports"]),
                         ["core::fmt", "core::fmt::Debug", "core::fmt::Formatter"])

    def test_a_fully_qualified_path_is_the_same_item(self):
        out, _ = self.scan({"src/lib.rs":
                            "pub fn f(v: Vec<u8>) -> Vec<u8> { let _ = ::std::vec::Vec::new();\n"
                            "    let _ = std::vec::Vec::new(); v }\n"})
        self.assertEqual(out["items"], {"std::vec::Vec": 2})

    def test_glob_counts_as_its_module(self):
        out, _ = self.scan({"src/lib.rs": "use std::net::*;\n"})
        self.assertEqual(sorted(out["imports"]), ["std::net"])

    def test_a_mod_on_the_same_line_as_its_attribute_is_seen(self):
        out, _ = self.scan({
            "src/lib.rs": '#[cfg(unix)] mod lin;\n#[cfg(target_os = "windows")] mod win;\n',
            "src/lin.rs": "pub fn b() { let _ = std::fs::read(\"x\"); }\n",
            "src/win.rs": "pub fn c() { let _ = std::fs::write(\"x\", b\"\"); }\n",
        })
        self.assertEqual(out["files"], 2)
        self.assertEqual(sorted(out["items"]), ["std::fs::read"])

    def test_path_attribute_routes_a_module(self):
        # The literal is blanked before the walk, so a #[path] that is read back
        # out of the blanked text is always lost and the module never loads.
        out, _ = self.scan({
            "src/lib.rs": '#[path = "x86_64/errno.rs"]\npub mod errno;\n',
            "src/x86_64/errno.rs": "pub fn a() { let _ = std::fs::File::open(\"x\"); }\n",
        })
        self.assertEqual(out["files"], 2)
        self.assertIn("std::fs::File", out["items"])

    def test_a_cfg_false_mod_is_never_read(self):
        out, _ = self.scan({
            "src/lib.rs": '#[cfg(target_arch = "aarch64")]\nmod neon;\nmod plain;\n',
            "src/neon.rs": "pub fn a() { let _ = core::arch::aarch64::vreinterpretq(); }\n",
            "src/plain.rs": "pub fn b() { let _ = std::thread::spawn(|| {}); }\n",
        })
        self.assertEqual(out["files"], 2)
        self.assertEqual(sorted(out["items"]), ["std::thread::spawn"])


if __name__ == "__main__":
    unittest.main()
