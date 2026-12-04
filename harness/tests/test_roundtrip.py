"""The store's round-trip gate, driven from the harness.

`experiments/flat-store` is the flat store; `flat_roundtrip` is its round-trip
binary. This test builds that binary and runs it over the in-repo crates and over
generated inputs that exercise the bounded encodings, then asserts the JSON it
prints. It exists here, next to the other harness self-checks, because the claim
it makes — the store keeps every row the counter read, and its byte image
decodes back to the same rows — is the claim the middle-end budget rests on.

A machine without cargo fails the test rather than skipping it: a gate that
passes when the instrument is missing is a green check over nothing.
"""

import json
import os
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CRATE = os.path.join(ROOT, "experiments", "flat-store")
MANIFEST = os.path.join(CRATE, "Cargo.toml")
BIN = os.path.join(CRATE, "target", "release", "flat_roundtrip")


def toolchain_env():
    """`cargo` and `rustc` from the rustup shim directory, so they agree.

    `busty` prepends every installed rustup toolchain to PATH, oldest first: a
    bare `cargo` here can be 1.56 (which cannot read the flat store's v4
    lockfile) and a bare `rustc` can be a different version from the cargo that
    calls it. The shim directory resolves both to the default toolchain, which is
    what a shell would run.
    """
    env = dict(os.environ)
    shims = os.path.expanduser("~/.cargo/bin")
    if os.path.isdir(shims):
        env["PATH"] = shims + os.pathsep + env.get("PATH", "")
    return env


def build():
    done = subprocess.run(
        ["cargo", "build", "--release", "--bin", "flat_roundtrip", "--manifest-path", MANIFEST],
        cwd=ROOT, capture_output=True, text=True, timeout=600, env=toolchain_env(),
    )
    if done.returncode != 0:
        raise RuntimeError("cargo build failed: " + done.stderr[-2000:])


def run(roots, *flags):
    done = subprocess.run([BIN, *roots, *flags], capture_output=True, text=True, timeout=900)
    payload = None
    for line in done.stdout.splitlines():
        try:
            payload = json.loads(line)
        except json.JSONDecodeError:
            continue
    return done, payload


def write_tree(root, files):
    for path, text in files.items():
        full = os.path.join(root, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w", encoding="utf-8") as handle:
            handle.write(text)
    return root


class RoundTripTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        build()
        cls.tmp = tempfile.mkdtemp(prefix="busty-roundtrip-")
        cls.wide = write_tree(
            os.path.join(cls.tmp, "wide"),
            {"src/lib.rs": 'pub const BLOB: &str = "%s";\n' % ("a" * 70000)},
        )
        cls.utf8 = write_tree(
            os.path.join(cls.tmp, "utf8"),
            {"src/lib.rs": '//! caf\u00e9 \u65e5\u672c\u8a9e\n'
                           'pub fn jalape\u00f1o(caf\u00e9: u32) -> u32 { caf\u00e9 + 1 }\n',
             },
        )

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tmp, ignore_errors=True)

    def test_the_store_round_trips_every_in_repo_crate_with_no_diff(self):
        roots = [os.path.join(ROOT, "bench", "mid"), os.path.join(ROOT, "bench", "app")]
        done, payload = run(roots)
        self.assertIsNotNone(payload, done.stdout[:400] + done.stderr[-400:])
        self.assertEqual(done.returncode, 0, payload)
        self.assertEqual(payload["total"], len(roots))
        self.assertTrue(payload["ok"])
        self.assertEqual(payload["refused"], 0)
        for crate in payload["crates"]:
            self.assertEqual(crate["store_diff_lines"], 0, crate["root"])
            self.assertEqual(crate["source_diff_lines"], 0, crate["root"])
            self.assertEqual(crate["reintern_failures"], 0, crate["root"])
            self.assertGreater(crate["hir"], 0, "a crate with no nodes measured nothing")
            self.assertGreater(crate["defs"], 0)
            self.assertEqual(crate["defs"], crate["items"], "every item is one def")
            self.assertEqual(crate["hir"], crate["nodes"], "every node is one row")
            self.assertEqual(crate["store_sha256"], crate["decode_sha256"])
            self.assertGreater(crate["encoded_bytes"], 0)

    def test_the_width_bound_is_fired_by_a_real_literal_and_counted(self):
        done, payload = run([self.wide])
        # A clamped span is a loss, so the binary exits 3 on this tree by
        # design: the bound is exercised, and its cost is a red line and not a
        # green one.
        self.assertEqual(done.returncode, 3, payload["crates"][0]["source_diff"])
        crate = payload["crates"][0]
        self.assertEqual(crate["span_width_clamped"], 1)
        self.assertEqual(crate["widest_span_read"], 70002)
        self.assertEqual(crate["widest_span_stored"], 65535)
        self.assertEqual(crate["source_diff_lines"], 1, "the clamp is a diff")
        self.assertEqual(crate["store_diff_lines"], 0, "the clamp survives the codec")
        self.assertTrue(any("tail_bytes_lost=4467" in line
                            for line in crate["clamped_span_examples"]))
        self.assertFalse(crate["ok"])

    def test_multi_byte_text_keeps_byte_offsets_and_char_boundaries(self):
        done, payload = run([self.utf8])
        self.assertEqual(done.returncode, 0, payload)
        crate = payload["crates"][0]
        self.assertEqual(crate["utf8_boundary_failures"], 0)
        self.assertEqual(crate["source_diff_lines"], 0)
        self.assertGreater(crate["hir"], 5)

    def test_the_gate_fails_when_a_root_does_not_ingest(self):
        missing = os.path.join(self.tmp, "not-a-tree")
        done, payload = run([os.path.join(ROOT, "bench", "mid"), missing])
        self.assertNotEqual(done.returncode, 0, "a missing root is a failure")
        self.assertFalse(payload["ok"])
        self.assertTrue(payload["failed"])

    def test_the_gate_fails_on_an_empty_set(self):
        done, payload = run([])
        self.assertEqual(done.returncode, 2)
        self.assertIn("error", payload)


if __name__ == "__main__":
    unittest.main()
