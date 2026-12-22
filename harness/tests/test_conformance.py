"""The conformance rig answers honestly, including when the corpus is empty.

`conformance/corpus/` is a directory of cases, each one file, and
`conformance/scoreboard.json` is what a run of them wrote: how many pass, how many
busty refuses with a code, how many fail. The README's conformance block is
rendered from that artifact and re-derived here.

What these tests hold, in the order the crew's rules ask for them:

- the published table re-derives from the artifact, and every number in it is
  gated — edit one and the check fails;
- a corpus that shrank since the artifact was written fails the check, so a case
  cannot be deleted to make a fraction look better;
- an empty corpus fails rather than passing, on both paths — the gate and the
  measurement;
- a refusal is never a pass, and a pass is never granted on anything but a byte
  for byte match with rustc;
- a failure budget is a list of named cases, so a new failure fails the gate and a
  fixed one makes the gate ask to be tightened.

Nothing here builds the compiler: the live run is the `--gate` step in CI, which
needs a `bustc` this suite does not require. What is tested here is every rule the
live run is judged by, against synthetic observations.

Run with the other self-checks: ./busty selftest
"""

import contextlib
import hashlib
import importlib.util
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "conformance.py")
ARTIFACT = os.path.join(ROOT, "conformance", "scoreboard.json")
CORPUS = os.path.join(ROOT, "conformance", "corpus")
PAGE = os.path.join(ROOT, "README.md")


def load_module():
    spec = importlib.util.spec_from_file_location("conformance", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


conformance = load_module()

# The writer's own mode, and only the job that owns the writer sets this: the `derive`
# job of `.github/workflows/busty.yml` writes these artifacts and then runs these
# tests against the pair it just wrote. On a branch they are skipped, because what they
# assert is that a corpus and an artifact describing it are made true together — and a
# branch is not allowed to make that true: its corpus is ahead of master's record by
# every case it adds, which is the whole point of #112.
WRITER = os.environ.get("BUSTY_WRITER") == "1"


def run(*args):
    return subprocess.run([sys.executable, SCRIPT, "--json", *args], capture_output=True, text=True)


def ran(stdout, exit_code=0):
    return {"status": "ran", "code": None, "stdout": stdout, "stdout_bytes": stdout.encode(),
            "stdout_sha256": hashlib.sha256(stdout.encode()).hexdigest(), "exit": exit_code, "detail": ""}


def refused(code, message=""):
    return {"status": "refused", "code": code, "stdout": None, "exit": None, "detail": "",
            "message": message}


def failed_with(reason, detail=""):
    return {"status": reason, "code": None, "stdout": None, "exit": None, "detail": detail}


class BlockTest(unittest.TestCase):
    def test_the_page_rederives_from_the_artifact(self):
        result = run("--check")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(json.loads(result.stdout)["ok"])

    def test_every_published_number_is_gated(self):
        result = run("--mutate")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        tried, caught = json.loads(result.stdout)["mutations_caught"]
        self.assertEqual(caught, tried, "a mutation of the block passed the check")
        self.assertGreater(tried, 5, "the block publishes too few numbers for the gate to mean anything")

    def test_one_edited_number_fails_the_check(self):
        with open(PAGE) as f:
            page = f.read()
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        marker = "| **total** | **"
        start = page.index(marker) + len(marker)
        end = page.index("**", start)
        edited = page[:start] + str(int(page[start:end]) + 1) + page[end:]
        with tempfile.NamedTemporaryFile("w", suffix=".md", delete=False) as f:
            f.write(edited)
            path = f.name
        try:
            result = run("--check", "--page", path)
        finally:
            os.unlink(path)
        self.assertNotEqual(result.returncode, 0, "a hand-edited total passed the check")
        self.assertIn("does not re-derive", json.loads(result.stdout)["problems"][0])


class CorpusTest(unittest.TestCase):
    def test_a_corpus_that_shrank_fails_the_check(self):
        """A case deleted is a case not asked, so the scoreboard must notice."""
        cases, _ = conformance.load_corpus(CORPUS)
        self.assertGreater(len(cases), 0)
        with tempfile.TemporaryDirectory() as corpus:
            for case in cases[:-1]:
                target = os.path.join(corpus, case["category"])
                os.makedirs(target, exist_ok=True)
                source = os.path.join(ROOT, case["path"])
                destination = os.path.join(target, os.path.basename(case["path"]))
                # A case is one file, or a directory of files for a crate with
                # modules: copying it whole is what keeps every file of it in the
                # copied corpus.
                if os.path.isdir(source):
                    shutil.copytree(source, destination)
                else:
                    shutil.copy(source, destination)
            with open(ARTIFACT) as f:
                artifact = json.load(f)
            with open(PAGE) as f:
                page = f.read()
            problems = conformance.check(page, artifact, corpus=corpus,
                                         floor={"min_cases": 0, "min_passed": 0, "failed_exempt": []})
        self.assertTrue(any("without `--write`" in problem for problem in problems), problems)

    def test_an_empty_corpus_fails_the_gate_rather_than_passing(self):
        with tempfile.TemporaryDirectory() as corpus:
            result = run("--gate", "--corpus", corpus)
        self.assertNotEqual(result.returncode, 0, "an empty corpus passed the gate")
        problems = json.loads(result.stdout)["problems"]
        self.assertTrue(any("empty corpus" in problem for problem in problems), problems)

    def test_an_artifact_of_no_case_fails_the_check(self):
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        artifact["totals"]["cases"] = 0
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(artifact, f)
            path = f.name
        try:
            result = run("--check", "--artifact", path)
        finally:
            os.unlink(path)
        self.assertNotEqual(result.returncode, 0, "a scoreboard of nothing passed as a result")

    def test_a_case_one_directory_out_fails_rather_than_not_running(self):
        with tempfile.TemporaryDirectory() as corpus:
            with open(os.path.join(corpus, "stray.rs"), "w") as f:
                f.write("// kind = \"pass\"\n// stdout = \"\"\n// exit = 0\n// ---\nfn main() {}\n")
            with self.assertRaises(conformance.CaseError):
                conformance.load_corpus(corpus)
            os.unlink(os.path.join(corpus, "stray.rs"))
            os.makedirs(os.path.join(corpus, "slice", "deeper"))
            with open(os.path.join(corpus, "slice", "deeper", "stray.rs"), "w") as f:
                f.write("// ---\nfn main() {}\n")
            with self.assertRaises(conformance.CaseError):
                conformance.load_corpus(corpus)

    def test_a_header_value_that_is_not_json_exits_2_with_a_message(self):
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice"))
            with open(os.path.join(corpus, "slice", "case.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = "unterminated\n// exit = 0\n// ---\nfn main() {}\n')
            result = run("--run", "--corpus", corpus)
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("not a JSON string", json.loads(result.stdout)["problems"][0])

    def test_a_file_in_the_corpus_that_is_not_a_case_is_an_error(self):
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice"))
            with open(os.path.join(corpus, "slice", "notes.md"), "w") as f:
                f.write("scratch\n")
            with self.assertRaises(conformance.CaseError):
                conformance.load_corpus(corpus)

    def test_a_case_a_glob_cannot_see_is_an_error(self):
        """The glob skips a leading `.` and `os.walk` does not: no case may be invisible."""
        for relative in [("slice", ".case.rs"), (".hidden", "case.rs")]:
            with tempfile.TemporaryDirectory() as corpus:
                os.makedirs(os.path.join(corpus, "slice"))
                directory, name = relative
                os.makedirs(os.path.join(corpus, directory), exist_ok=True)
                with open(os.path.join(corpus, directory, name), "w") as f:
                    f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n')
                with self.assertRaises(conformance.CaseError) as raised:
                    conformance.load_corpus(corpus)
                self.assertIn("does not load", str(raised.exception))

    def test_a_byte_order_mark_does_not_hide_the_header(self):
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice"))
            with open(os.path.join(corpus, "slice", "case.rs"), "wb") as f:
                f.write(b'\xef\xbb\xbf// kind = "pass"\n// stdout = "hi\\n"\n// exit = 0\n// ---\nfn main() {}\n')
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual(len(cases), 1)
        self.assertEqual(cases[0]["kind"], "pass")
        self.assertEqual(cases[0]["expect_stdout"], "hi\n")

    def test_a_row_whose_kind_moved_is_a_check_failure(self):
        """The case file decides the kind: a re-render that flips a row is a claim about a program."""
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        with open(PAGE) as f:
            page = f.read()
        # The example is derived, not taken from wherever the artifact happens to list a
        # refusal first: a branch that promotes a case — `arrays/frame_over_budget.rs`, whose
        # header says `pass` while master's record still says `refuse` — makes that row the
        # one whose two copies already disagree, and flipping it then changes nothing to
        # detect. So the row is the first refusal whose own case file still declares one.
        def declared_kind(path):
            with open(os.path.join(ROOT, path)) as handle:
                for line in handle:
                    if line.startswith("// kind ="):
                        return line.split("=", 1)[1].strip().strip('"')
                    if line.startswith("// ---"):
                        break
            return None

        refused = next(row for row in artifact["cases"]
                       if row["kind"] == "refuse" and declared_kind(row["case"]) == "refuse")
        refused["kind"] = "pass"
        rendered = conformance.page_with(page, conformance.render(artifact))
        problems = conformance.check(rendered, artifact,
                                     floor={"min_cases": 0, "min_passed": 0, "failed_exempt": []})
        self.assertTrue(any("and its case file declares `refuse`" in problem for problem in problems), problems)

    def test_the_corpus_root_message_says_where_the_case_is(self):
        with tempfile.TemporaryDirectory() as corpus:
            with open(os.path.join(corpus, "stray.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n')
            with self.assertRaises(conformance.CaseError) as raised:
                conformance.load_corpus(corpus)
        self.assertIn("at the corpus root", str(raised.exception))

    def test_a_page_with_no_block_names_the_page_it_was_given(self):
        with tempfile.TemporaryDirectory() as scratch:
            page = os.path.join(scratch, "other.md")
            with open(page, "w") as f:
                f.write("no block here\n")
            result = run("--check", "--page", page)
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("other.md has no conformance block", json.loads(result.stdout)["problems"][0])

    def test_a_header_key_declared_twice_or_unknown_is_an_error(self):
        for body, why in [
            ('// kind = "pass"\n// stdout = "hi\\n"\n// exit = 0\n// exit = 3\n// ---\nfn main() {}\n', "twice"),
            ('// kind = "pass"\n// stdout = "hi\\n"\n// exit = 0\n// stdot = "typo"\n// ---\nfn main() {}\n',
             "not a case key"),
        ]:
            with tempfile.TemporaryDirectory() as corpus:
                os.makedirs(os.path.join(corpus, "slice"))
                path = os.path.join(corpus, "slice", "case.rs")
                with open(path, "w") as f:
                    f.write(body)
                with self.assertRaises(conformance.CaseError) as raised:
                    conformance.load_corpus(corpus)
                self.assertIn(why, str(raised.exception))

    def test_a_header_comment_that_quotes_an_assignment_is_prose(self):
        """`// let mut v = Vec::new();` above `// ---` is a sentence, not the key `let mut v`.

        It used to refuse the whole run before anything was measured, and three case-writing
        cycles in one evening went into a header that looked right and a gate that refused.
        """
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice"))
            with open(os.path.join(corpus, "slice", "case.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = "3\\n"\n// exit = 0\n//\n'
                        '// The shape under test: let mut v = Vec::new(); is a binding, and\n'
                        '// type A2 = Foo<u8> is an alias. Neither line is a key.\n'
                        '// ---\nfn main() { println!("3"); }\n')
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual(len(cases), 1)
        self.assertEqual(cases[0]["kind"], "pass")
        self.assertEqual(cases[0]["expect_stdout"], "3\n")
        self.assertEqual(cases[0]["expect_exit"], 0)

    def test_the_prose_predicate_keeps_a_declaration_a_declaration(self):
        """The premise is the key table's shape, so it is asserted against the table itself.

        A key with whitespace in it would be a key no header could declare, because the
        reader would read that line as prose; and a `key = value` line whose key is one of
        the table's must never be read as prose, or a case would silently lose its contract.
        """
        self.assertEqual([key for key in conformance.CASE_KEYS if any(c.isspace() for c in key)], [])
        for key in conformance.CASE_KEYS:
            self.assertFalse(conformance.header_prose('%s = "x"' % key), key)
        self.assertTrue(conformance.header_prose("let\tmut v = 0"), "a tab is whitespace")
        self.assertTrue(conformance.header_prose("the surface is absent"))
        self.assertTrue(conformance.header_prose(""))

    def test_a_header_key_its_kind_cannot_use_is_an_error(self):
        for body in [
            '// kind = "error"\n// code = "E0601"\n// stdout = "x\\n"\n// exit = 0\n// ---\nfn main() {}\n',
            '// kind = "refuse"\n// code = "BUSTY002"\n// rustc_code = "E0999"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n',
            '// kind = "pass"\n// code = "BUSTY001"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n',
            '// kind = "pass"\n// phrase = "on a `char`"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n',
            '// kind = "error"\n// code = "E0601"\n// phrase = "on a `char`"\n// ---\nfn main() {}\n',
            '// kind = "refuse"\n// code = "BUSTY002"\n// phrase = "  "\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n',
        ]:
            with tempfile.TemporaryDirectory() as corpus:
                os.makedirs(os.path.join(corpus, "slice"))
                with open(os.path.join(corpus, "slice", "case.rs"), "w") as f:
                    f.write(body)
                with self.assertRaises(conformance.CaseError):
                    conformance.load_corpus(corpus)

    def test_a_refuse_row_carries_the_phrase_it_pins(self):
        body = ('// kind = "refuse"\n// code = "BUSTY002"\n// stdout = "x\\n"\n// exit = 0\n'
                '// phrase = "on a `char`"\n// ---\nfn main() {}\n')
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "fmt"))
            with open(os.path.join(corpus, "fmt", "case.rs"), "w") as f:
                f.write(body)
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual(len(cases), 1)
        self.assertEqual(cases[0]["expect_phrase"], "on a `char`")
    def test_an_error_case_may_declare_that_rustc_emits_no_code(self):
        """`rustc_code = "none"` is the reference for a refusal that carries no
        `E0xxx`; anything else in `rustc_code` is still a code or an error."""
        accepted = '// kind = "error"\n// code = "BUSTY002"\n// rustc_code = "none"\n// ---\nfn main() {}\n'
        rejected = '// kind = "error"\n// code = "BUSTY002"\n// rustc_code = "nothing"\n// ---\nfn main() {}\n'
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice"))
            with open(os.path.join(corpus, "slice", "case.rs"), "w") as f:
                f.write(accepted)
            cases, _ = conformance.load_corpus(corpus)
            self.assertEqual(cases[0]["rustc_code"], conformance.NO_RUSTC_CODE)
            with open(os.path.join(corpus, "slice", "case.rs"), "w") as f:
                f.write(rejected)
            with self.assertRaises(conformance.CaseError) as raised:
                conformance.load_corpus(corpus)
        self.assertIn("rustc_code", str(raised.exception))

    def test_editing_a_header_changes_the_corpus_digest(self):
        """The header is the contract, so a moved `code` is a changed corpus."""
        cases, _ = conformance.load_corpus(CORPUS)
        with tempfile.TemporaryDirectory() as corpus:
            for case in cases:
                relative = case["path"].split("conformance/corpus/")[1]
                target = os.path.join(corpus, os.path.dirname(relative))
                os.makedirs(target, exist_ok=True)
                source = os.path.join(ROOT, case["path"])
                if os.path.isdir(source):
                    shutil.copytree(source, os.path.join(corpus, relative))
                    continue
                with open(source, "rb") as source_file:
                    body = source_file.read()
                with open(os.path.join(corpus, relative), "wb") as f:
                    f.write(body)
            _, before = conformance.load_corpus(corpus)
            victim = os.path.join(corpus, "slice", "hello.rs")
            with open(victim) as f:
                text = f.read().replace('// stdout = "hello\\n"', '// stdout = "hello\\n "')
            with open(victim, "w") as f:
                f.write(text)
            _, after = conformance.load_corpus(corpus)
        self.assertNotEqual(after, before, "a changed header left the digest alone")

    def test_a_corpus_path_that_is_not_a_directory_is_exit_2_with_json(self):
        """A `--corpus` that names nothing is a bad argument, not a crash: 450e1c51
        answered it with exit 2 and a problem line, and a loader that raises
        `FileNotFoundError` would answer with a traceback."""
        missing = os.path.join(tempfile.mkdtemp(), "not-a-corpus")
        result = run("--check", "--corpus", missing)
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("is not a directory", json.loads(result.stdout)["problems"][0])

    def test_two_paths_with_one_case_name_are_an_error(self):
        """`x.rs` and `x/` are two paths for one case name, and every row, gate
        entry and staged directory is keyed by that name — so the loader refuses the
        pair rather than letting one of them shadow the other."""
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice", "dup"))
            header = '// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n'
            with open(os.path.join(corpus, "slice", "dup.rs"), "w") as f:
                f.write(header)
            with open(os.path.join(corpus, "slice", "dup", "main.rs"), "w") as f:
                f.write(header)
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.load_corpus(corpus)
        self.assertIn("two cases with one name", str(caught.exception))

    def test_a_broken_case_file_exits_2_with_json_not_a_traceback(self):
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice"))
            with open(os.path.join(corpus, "slice", "broken.rs"), "w") as f:
                f.write('// kind = "pass"\nfn main() {}\n')
            result = run("--run", "--corpus", corpus)
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("// ---", json.loads(result.stdout)["problems"][0])

    def test_an_artifact_with_no_case_is_exit_4_not_a_traceback(self):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            f.write("{}")
            path = f.name
        try:
            result = run("--check", "--artifact", path)
        finally:
            os.unlink(path)
        self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
        self.assertIn("no case", json.loads(result.stdout)["problems"][0])

    def test_run_text_is_a_rendering_and_not_a_verdict(self):
        """The same corpus cannot be exit 0 as JSON and exit 2 as text."""
        import shutil as _shutil
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice"))
            _shutil.copy(os.path.join(CORPUS, "slice", "hello.rs"), os.path.join(corpus, "slice", "hello.rs"))
            as_json = run("--run", "--corpus", corpus)
            as_text = subprocess.run([sys.executable, SCRIPT, "--run", "--corpus", corpus, "--text"],
                                     capture_output=True, text=True)
        # The property is that the flag does not change the status; that the status
        # is 0 needs a compiler, and this suite runs in CI before one is built.
        self.assertEqual(as_json.returncode, as_text.returncode, as_text.stdout + as_text.stderr)
        if os.path.exists(os.path.join(ROOT, "compiler", "target", "debug", "bustc")):
            self.assertEqual(as_json.returncode, 0, as_text.stdout)

    def test_a_missing_artifact_exits_4(self):
        result = run("--check", "--artifact", "/tmp/conformance-no-such-artifact.json")
        self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
        self.assertIn("no such file", json.loads(result.stdout)["problems"][0].lower())

    def test_a_relative_bustc_is_refused_rather_than_read_as_nocode(self):
        """`cargo` runs in the staged crate's directory, so a relative `RUSTC=` names
        nothing there: every case reads `nocode`, which is a broken invocation wearing
        the shape of a broken compiler. The rig refuses it by name instead."""
        result = run("--run", "--bustc", os.path.join("compiler", "target", "debug", "bustc"))
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("relative path", json.loads(result.stdout)["problems"][0])

    def test_a_bare_exit_token_is_told_to_be_an_integer(self):
        with self.assertRaises(conformance.CaseError) as caught:
            conformance.parse_value("exit", "zero")
        self.assertIn("bare integer", str(caught.exception))

    def test_a_label_outside_the_repository_is_the_path_it_was_given(self):
        self.assertEqual(conformance._label("/tmp/floor0.json", "conformance/floor.json"), "/tmp/floor0.json")
        self.assertEqual(conformance._label(os.path.join(ROOT, "conformance", "floor.json"),
                                            "conformance/floor.json"),
                         os.path.join("conformance", "floor.json"))

    def test_a_case_file_that_cannot_be_read_is_a_case_error(self):
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice"))
            path = os.path.join(corpus, "slice", "locked.rs")
            with open(path, "w") as f:
                f.write('// kind = "pass"\n// stdout = "x\\n"\n// exit = 0\n// ---\nfn main() {}\n')
            os.chmod(path, 0)
            try:
                with self.assertRaises(conformance.CaseError) as caught:
                    conformance.load_corpus(corpus)
            finally:
                os.chmod(path, 0o644)
        self.assertIn("cannot be read", str(caught.exception))

    def test_a_case_directory_carries_the_files_its_mod_declarations_reach(self):
        """A crate with modules is a directory: the root holds the header, and the
        files beside it are the modules the root's `mod` declarations name."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(os.path.join(case, "shapes"))
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = "x\\n"\n// exit = 0\n// ---\nmod shapes;\nfn main() { println!("x"); }\n')
            with open(os.path.join(case, "shapes", "mod.rs"), "w") as f:
                f.write("pub fn area() -> i32 { 1 }\n")
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual(len(cases), 1)
        self.assertEqual(cases[0]["name"], "multi")
        self.assertEqual(cases[0]["source"], 'mod shapes;\nfn main() { println!("x"); }\n')
        self.assertEqual([name for name, _ in cases[0]["files"]], [os.path.join("shapes", "mod.rs")])

    def test_a_file_an_inline_module_declares_is_reached_under_its_own_directory(self):
        """`mod outer { pub mod leaf; }` reads `outer/leaf.rs`: an inline module is a
        directory level of the module path, and the scan has to know that or it would
        call the file unreachable."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(os.path.join(case, "outer"))
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\n'
                        "mod outer {\n    pub mod leaf;\n}\nfn main() {}\n")
            with open(os.path.join(case, "outer", "leaf.rs"), "w") as f:
                f.write("pub fn value() -> i32 { 7 }\n")
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual([name for name, _ in cases[0]["files"]], [os.path.join("outer", "leaf.rs")])

    def test_a_module_file_reaches_its_children_under_its_own_directory(self):
        """`shapes.rs` declaring `mod point;` reads `shapes/point.rs`, not
        `point.rs` beside the file: the module directory is the file's stem."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(os.path.join(case, "shapes"))
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nmod shapes;\nfn main() {}\n')
            with open(os.path.join(case, "shapes.rs"), "w") as f:
                f.write("pub mod point;\n")
            with open(os.path.join(case, "shapes", "point.rs"), "w") as f:
                f.write("pub struct Point;\n")
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual(
            [name for name, _ in cases[0]["files"]],
            ["shapes.rs", os.path.join("shapes", "point.rs")],
        )

    def test_a_file_an_include_reaches_is_staged(self):
        """`include!("sibling.rs")` splices a file no `mod` declares, and it is
        resolved from the directory of the file that writes the invocation."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(os.path.join(case, "parts"))
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\n'
                        "mod inner {\n    include!(\"parts/leaf.rs\");\n}\nfn main() {}\n")
            with open(os.path.join(case, "parts", "leaf.rs"), "w") as f:
                f.write("pub fn leaf() {}\n")
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual([name for name, _ in cases[0]["files"]], [os.path.join("parts", "leaf.rs")])

    def test_an_include_folded_from_a_concat_reaches_its_file(self):
        """`concat!("part_", "one.rs")` folds to the literal it equals, and an
        argument this reader cannot fold — `env!("OUT_DIR")` — reaches nothing."""
        self.assertEqual(conformance.included_files('include!(concat!("part_", "one.rs"));'),
                         ["part_one.rs"])
        self.assertEqual(conformance.included_files('include!(concat!(env!("OUT_DIR"), "/gen.rs"));'), [])
        self.assertEqual(conformance.included_files('// include!("gone.rs");\nlet s = "include!(\"gone.rs\")";'), [])

    def test_a_file_no_mod_declaration_reaches_is_an_error(self):
        """Neither compiler would read an unreached file, so a case holding one would
        count a file it never compiled."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(case)
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n')
            with open(os.path.join(case, "orphan.rs"), "w") as f:
                f.write("pub fn nobody() {}\n")
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.load_corpus(corpus)
        self.assertIn("not reachable", str(caught.exception))

    def test_an_empty_directory_in_a_case_is_an_error(self):
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(os.path.join(case, "empty"))
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n')
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.load_corpus(corpus)
        self.assertIn("is an empty directory", str(caught.exception))

    def test_a_lifetime_does_not_hide_a_mod_declaration(self):
        """`&'static str` is not a char literal: reading it as one would swallow the
        rest of the file and call a declared module unreachable."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(case)
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\n'
                        "mod leaf;\n\nfn label() -> &'static str {\n    leaf::label()\n}\n\n"
                        "fn main() {}\n")
            with open(os.path.join(case, "leaf.rs"), "w") as f:
                f.write('pub fn label() -> &\'static str {\n    "leaf"\n}\n')
            staged = dict(conformance.case_files(case)[2])
        self.assertEqual(sorted(staged), ["leaf.rs"])

    def test_an_orphan_beside_a_declared_module_names_the_case(self):
        """The reachability guard has to report the *case*, not the last module
        directory it walked: rebinding the case path inside the loop made this
        shape a ValueError with no filename instead of a CaseError."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(case)
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nmod outer;\nfn main() {}\n')
            with open(os.path.join(case, "outer.rs"), "w") as f:
                f.write("pub fn leaf() {}\n")
            with open(os.path.join(case, "stray.rs"), "w") as f:
                f.write("pub fn nothing() {}\n")
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.case_files(case)
        message = str(caught.exception)
        self.assertIn("is not reachable", message)
        self.assertIn("stray.rs", message)

    def test_a_module_file_named_main_is_a_module_not_the_root(self):
        """`a.rs` declaring `mod main;` reaches `a/main.rs`, and that file's own
        `mod leaf;` reaches `a/main/leaf.rs` — the stem rule applies to a module
        whatever it is called; only the case's root file is the crate root."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(os.path.join(case, "a", "main"))
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nmod a;\nfn main() {}\n')
            with open(os.path.join(case, "a.rs"), "w") as f:
                f.write("mod main;\n")
            with open(os.path.join(case, "a", "main.rs"), "w") as f:
                f.write("mod leaf;\n")
            with open(os.path.join(case, "a", "main", "leaf.rs"), "w") as f:
                f.write("pub fn leaf() {}\n")
            staged = dict(conformance.case_files(case)[2])
        self.assertEqual(
            sorted(staged), ["a.rs", "a/main.rs", "a/main/leaf.rs"]
        )

    def test_a_path_attribute_reaches_the_file_it_names(self):
        """`#[path = "renamed.rs"] mod shapes;` reaches `renamed.rs` and not the
        `shapes.rs` a by-name search would look for: staging a file neither compiler
        reads is an error, and calling one they both read unreachable is the same
        defect from the other side."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(case)
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\n'
                        '#[path = "renamed.rs"]\nmod shapes;\nfn main() {}\n')
            with open(os.path.join(case, "renamed.rs"), "w") as f:
                f.write("pub fn area() -> i32 { 1 }\n")
            staged = dict(conformance.case_files(case)[2])
        self.assertEqual(sorted(staged), ["renamed.rs"])

    def test_a_path_attribute_is_read_against_the_declaring_files_directory(self):
        """A `#[path]` inside `a.rs` is relative to the directory `a.rs` is in, not to
        the `a/` its own `mod leaf;` would search: reading it the other way calls
        `b.rs` unreachable, which is what this scan did before the loader was fixed."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(case)
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nmod a;\nfn main() {}\n')
            with open(os.path.join(case, "a.rs"), "w") as f:
                f.write('#[path = "b.rs"]\npub mod inner;\n')
            with open(os.path.join(case, "b.rs"), "w") as f:
                f.write("pub fn v() -> i32 { 2 }\n")
            staged = dict(conformance.case_files(case)[2])
        self.assertEqual(sorted(staged), ["a.rs", "b.rs"])

    def test_a_path_modules_children_are_searched_beside_that_file(self):
        """`#[path = "x/impl.rs"] mod x;` puts the module in `x/`, so its `mod y;` is
        `x/y.rs`; the stem directory `x/impl/` is not searched, and a case shipping
        only that file is one rustc never reads."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(os.path.join(case, "x"))
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\n'
                        '#[path = "x/impl.rs"]\nmod x;\nfn main() {}\n')
            with open(os.path.join(case, "x", "impl.rs"), "w") as f:
                f.write("pub mod y;\n")
            with open(os.path.join(case, "x", "y.rs"), "w") as f:
                f.write("pub fn v() -> i32 { 3 }\n")
            staged = dict(conformance.case_files(case)[2])
        self.assertEqual(sorted(staged), [os.path.join("x", "impl.rs"), os.path.join("x", "y.rs")])

        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(os.path.join(case, "x", "impl"))
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\n'
                        '#[path = "x/impl.rs"]\nmod x;\nfn main() {}\n')
            with open(os.path.join(case, "x", "impl.rs"), "w") as f:
                f.write("pub mod y;\n")
            with open(os.path.join(case, "x", "impl", "y.rs"), "w") as f:
                f.write("pub fn v() -> i32 { 4 }\n")
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.case_files(case)
        self.assertIn("not reachable", str(caught.exception))

    def test_a_case_directory_holding_a_non_source_is_an_error(self):
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(case)
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n')
            with open(os.path.join(case, "notes.txt"), "w") as f:
                f.write("a note nobody compiles\n")
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.load_corpus(corpus)
        self.assertIn("is not a source", str(caught.exception))

    def binary_case(self, case, source_body, blob_name="blob.bin", blob=b"\x80\xff\x41"):
        """A case directory whose root is `main.rs` and which ships one fixture."""
        os.makedirs(case)
        with open(os.path.join(case, "main.rs"), "w") as f:
            f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\n' + source_body)
        if blob is not None:
            path = os.path.join(case, blob_name)
            os.makedirs(os.path.dirname(path) or case, exist_ok=True)
            with open(path, "wb") as f:
                f.write(blob)

    def test_a_binary_fixture_an_include_names_is_collected_byte_for_byte(self):
        """The whole point of the shape: `0x80 0xff 0x41` beside a case is a fixture
        when the case names it, and the rig hands the bytes on exactly."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "macros", "blob")
            self.binary_case(case, 'fn main() {\n    let b = include_bytes!("blob.bin");\n    println!("{}", b.len());\n}\n')
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual(cases[0]["blobs"], [("blob.bin", b"\x80\xff\x41")])
        self.assertEqual(cases[0]["files"], [])

    def test_a_binary_fixture_in_a_subdirectory_is_reached_by_its_path(self):
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "macros", "blob")
            self.binary_case(case, 'fn main() {\n    let b = include_bytes!("data/blob.bin");\n}\n',
                             blob_name="data/blob.bin", blob=b"\x00\xc3\x28")
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual(cases[0]["blobs"], [(os.path.join("data", "blob.bin"), b"\x00\xc3\x28")])

    def test_a_binary_fixture_nothing_names_is_not_a_source(self):
        """A `.bin` beside a case is a fixture only when the case reads it: otherwise
        it is litter that would be staged without either compiler seeing it."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "macros", "blob")
            self.binary_case(case, "fn main() {}\n")
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.load_corpus(corpus)
        self.assertIn("is not a source", str(caught.exception))
        self.assertIn("include_bytes!", str(caught.exception))

    def test_a_source_that_is_not_utf8_is_refused_as_a_source(self):
        """A fixture is a file `include_bytes!` folds, not an escape hatch for a broken
        `.rs`: rustc reads a source as text, so a case whose root will not decode is a
        case the rig cannot state."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "macros", "blob")
            self.binary_case(case, "fn main() {}\n")
            with open(os.path.join(case, "main.rs"), "ab") as f:
                f.write(b"\xff")
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.load_corpus(corpus)
        self.assertIn("cannot be read as UTF-8 source", str(caught.exception))

    def test_staging_writes_a_fixture_at_its_path_with_its_own_bytes(self):
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "macros", "blob")
            self.binary_case(case, 'fn main() {\n    let b = include_bytes!("data/blob.bin");\n}\n',
                             blob_name="data/blob.bin")
            cases, _ = conformance.load_corpus(corpus)
            with tempfile.TemporaryDirectory() as work:
                staged = conformance.stage(cases[0], work)
                with open(os.path.join(staged, "src", "data", "blob.bin"), "rb") as f:
                    written = f.read()
        self.assertEqual(written, b"\x80\xff\x41")

    def test_a_fixture_change_changes_the_case(self):
        """The digest covers the fixture's bytes, so a blob that moved is a changed
        case and the derived record has to be rewritten for it."""
        digests = []
        for blob in (b"\x80\xff\x41", b"\x80\xff\x42"):
            with tempfile.TemporaryDirectory() as corpus:
                case = os.path.join(corpus, "macros", "blob")
                self.binary_case(case, 'fn main() {\n    let b = include_bytes!("blob.bin");\n}\n', blob=blob)
                digests.append(conformance.load_corpus(corpus)[0][0]["file_sha256"])
        self.assertNotEqual(digests[0], digests[1])

    def test_corpus_fixtures_names_exactly_the_files_cases_ship_as_blobs(self):
        """`check_derived` asks this question of a change set, so it has to be the
        corpus's own answer and not a filename rule."""
        with tempfile.TemporaryDirectory() as corpus:
            self.binary_case(os.path.join(corpus, "macros", "named"),
                             'fn main() {\n    let b = include_bytes!("blob.bin");\n}\n')
            self.assertEqual(conformance.corpus_fixtures(corpus), {os.path.join("macros", "named", "blob.bin")})

    def test_staging_a_case_directory_writes_its_modules_beside_the_root(self):
        """The paths are the contract: `mod shapes;` in `main.rs` finds `src/shapes.rs`,
        and `shapes/mod.rs`'s children find `src/shapes/*.rs`."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "slice", "multi")
            os.makedirs(os.path.join(case, "shapes"))
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nmod shapes;\nfn main() {}\n')
            with open(os.path.join(case, "shapes", "mod.rs"), "w") as f:
                f.write("pub mod point;\n")
            with open(os.path.join(case, "shapes", "point.rs"), "w") as f:
                f.write("pub struct Point;\n")
            cases, _ = conformance.load_corpus(corpus)
            with tempfile.TemporaryDirectory() as work:
                staged = conformance.stage(cases[0], work)
                written = sorted(
                    os.path.relpath(os.path.join(root, name), os.path.join(staged, "src"))
                    for root, _, names in os.walk(os.path.join(staged, "src"))
                    for name in names
                )
        self.assertEqual(written, ["main.rs", os.path.join("shapes", "mod.rs"), os.path.join("shapes", "point.rs")])

    def test_a_case_that_ships_a_manifest_is_staged_at_its_own_paths(self):
        """A case that ships a `Cargo.toml` owns its layout: the crate root is the
        file its `[[bin]] path` names, every file lands at the path the case holds it
        at, and a file no declaration reaches is the decoy the case exists to tell
        apart from the module a wrong rule would pick."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "crate", "outside")
            os.makedirs(os.path.join(case, "other"))
            with open(os.path.join(case, "Cargo.toml"), "w") as f:
                f.write('[package]\nname = "outside"\nversion = "0.0.0"\nedition = "2024"\n\n'
                        '[[bin]]\nname = "outside"\npath = "other/entry.rs"\n\n[workspace]\n')
            with open(os.path.join(case, "other", "entry.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = "beside\\n"\n// exit = 0\n// ---\n'
                        "mod b;\n\nfn main() { println!(\"{}\", b::VALUE); }\n")
            with open(os.path.join(case, "other", "b.rs"), "w") as f:
                f.write('pub const VALUE: &str = "beside";\n')
            with open(os.path.join(case, "b.rs"), "w") as f:
                f.write('pub const VALUE: &str = "by the package root";\n')
            cases, _ = conformance.load_corpus(corpus)
            with tempfile.TemporaryDirectory() as work:
                staged = conformance.stage(cases[0], work)
                written = sorted(
                    os.path.relpath(os.path.join(root, name), staged)
                    for root, _, names in os.walk(staged)
                    for name in names
                    if "target" not in root
                )
        self.assertEqual(cases[0]["root"], os.path.join("other", "entry.rs"))
        self.assertEqual(written, sorted(["Cargo.toml", os.path.join("other", "entry.rs"),
                                          os.path.join("other", "b.rs"), "b.rs"]))

    def test_a_declared_second_crate_stages_at_its_own_relative_paths(self):
        """A dependency the case declares by path is a crate the case builds, and its
        files keep the paths its own manifest reads them by: `helper`'s `[lib] path =
        "src/lib.rs"` is relative to `helper/`, so the staged copy has to be too."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "crate", "linked")
            os.makedirs(os.path.join(case, "helper", "src"))
            with open(os.path.join(case, "Cargo.toml"), "w") as f:
                f.write('[package]\nname = "linked"\nversion = "0.0.0"\nedition = "2024"\n\n'
                        '[[bin]]\nname = "linked"\npath = "main.rs"\n\n'
                        '[dependencies]\nhelper = { path = "helper" }\n\n[workspace]\n')
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = "7\\n"\n// exit = 0\n// ---\n'
                        'fn main() { println!("{}", helper::VALUE); }\n')
            with open(os.path.join(case, "helper", "Cargo.toml"), "w") as f:
                f.write('[package]\nname = "helper"\nversion = "0.0.0"\nedition = "2024"\n\n'
                        '[lib]\npath = "src/lib.rs"\n')
            with open(os.path.join(case, "helper", "src", "lib.rs"), "w") as f:
                f.write("pub const VALUE: u64 = 7;\n")
            cases, _ = conformance.load_corpus(corpus)
            with tempfile.TemporaryDirectory() as work:
                staged = conformance.stage(cases[0], work)
                written = sorted(
                    os.path.relpath(os.path.join(root, name), staged)
                    for root, _, names in os.walk(staged)
                    for name in names
                    if "target" not in root
                )
        self.assertEqual(cases[0]["root"], "main.rs")
        self.assertEqual(written, sorted(["Cargo.toml", "main.rs",
                                          os.path.join("helper", "Cargo.toml"),
                                          os.path.join("helper", "src", "lib.rs")]))

    def test_a_manifest_no_crate_declares_is_refused(self):
        """The rule is a relationship, not a name: a `Cargo.toml` the case's own
        manifests never name is a file the case does not build, so it is refused
        rather than staged on the strength of being called `Cargo.toml`."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "crate", "stray")
            os.makedirs(os.path.join(case, "stray"))
            with open(os.path.join(case, "Cargo.toml"), "w") as f:
                f.write('[package]\nname = "stray"\nversion = "0.0.0"\nedition = "2024"\n\n'
                        '[[bin]]\nname = "stray"\npath = "main.rs"\n\n[workspace]\n')
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n')
            with open(os.path.join(case, "stray", "Cargo.toml"), "w") as f:
                f.write('[package]\nname = "other"\nversion = "0.0.0"\nedition = "2024"\n')
            with open(os.path.join(case, "stray", "lib.rs"), "w") as f:
                f.write("pub const VALUE: u64 = 1;\n")
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.load_corpus(corpus)
        self.assertIn("is not a source", str(caught.exception))
        self.assertIn(os.path.join("stray", "Cargo.toml"), str(caught.exception))

    def test_a_declared_crate_that_leaves_the_case_is_not_staged(self):
        """A `path` outside the case is cargo's to read, not the rig's to stage: the
        case ships only what it holds, so a declaration that points outward resolves
        to nothing here and stages no second crate."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "crate", "outside")
            os.makedirs(case)
            with open(os.path.join(case, "Cargo.toml"), "w") as f:
                f.write('[package]\nname = "outside"\nversion = "0.0.0"\nedition = "2024"\n\n'
                        '[[bin]]\nname = "outside"\npath = "main.rs"\n\n'
                        '[dependencies]\nfar = { path = "../far" }\n\n[workspace]\n')
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n')
            cases, _ = conformance.load_corpus(corpus)
        self.assertEqual([name for name, _ in cases[0]["files"]], [])

    def test_a_manifest_naming_a_root_the_case_does_not_ship_is_an_error(self):
        """The root is read from the manifest, so a manifest naming a file nothing
        wrote is a case no compiler would build — and saying that is the difference
        between a broken case and a case with no source."""
        with tempfile.TemporaryDirectory() as corpus:
            case = os.path.join(corpus, "crate", "outside")
            os.makedirs(case)
            with open(os.path.join(case, "Cargo.toml"), "w") as f:
                f.write('[package]\nname = "outside"\nversion = "0.0.0"\nedition = "2024"\n\n'
                        '[[bin]]\nname = "outside"\npath = "other/entry.rs"\n\n[workspace]\n')
            with open(os.path.join(case, "main.rs"), "w") as f:
                f.write('// kind = "pass"\n// stdout = ""\n// exit = 0\n// ---\nfn main() {}\n')
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.load_corpus(corpus)
        self.assertIn("other/entry.rs", str(caught.exception))
        self.assertIn("does not ship", str(caught.exception))

    def test_a_directory_named_like_a_case_is_an_error(self):
        with tempfile.TemporaryDirectory() as corpus:
            os.makedirs(os.path.join(corpus, "slice", "not_a_case.rs"))
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.load_corpus(corpus)
        self.assertIn("is a directory whose name ends in `.rs`", str(caught.exception))

    def test_a_refuse_case_may_only_name_the_surface_code(self):
        """`BUSTY001` is an internal invariant; a `refuse` case asking for it is a hole."""
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "invariant.rs")
            with open(path, "w") as f:
                f.write('// kind = "refuse"\n// code = "BUSTY001"\n// stdout = "x\\n"\n// exit = 0\n'
                        '// ---\nstruct S;\n')
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.parse_case(path)
        self.assertIn("only 'BUSTY002' means the surface is not implemented", str(caught.exception))

    def test_a_blank_line_inside_the_header_names_the_line_it_ended_on(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "blank.rs")
            with open(path, "w") as f:
                f.write('// kind = "pass"\n// stdout = "x"\n\n// ---\nfn main() {}\n')
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.parse_case(path)
        self.assertIn("a blank line at line 3 ends the header", str(caught.exception))

    def test_every_case_declares_what_conformance_demands_of_it(self):
        cases, _ = conformance.load_corpus(CORPUS)
        self.assertGreaterEqual(len(cases), 20, "the starter corpus is the floor's subject")
        for case in cases:
            self.assertIn(case["kind"], conformance.KINDS, case["path"])
            if case["kind"] in ("pass", "refuse"):
                self.assertIsInstance(case["expect_stdout"], str, case["path"])
                self.assertIsInstance(case["expect_exit"], int, case["path"])
            if case["kind"] in ("refuse", "error"):
                self.assertRegex(case["expect_code"] or "", conformance.CODED, case["path"])
            if case["kind"] == "error":
                # `none` is the one value that is not a code: an `error` case declares
                # it for a rustc refusal that carries no `E0xxx` at all.
                if case["rustc_code"] != conformance.NO_RUSTC_CODE:
                    self.assertRegex(case["rustc_code"] or "", conformance.CODED, case["path"])


class GateTest(unittest.TestCase):
    """The live run against the committed scoreboard, row by row.

    Every test here states the reason it expects, and derives its floor from the
    rows it builds. A hard-coded floor was round 4's orange: with `min_passed: 2`
    over one-row artifacts, `assertTrue(gate(...))` was satisfied by "1 cases pass
    and the floor is 2", so the rule under test was never reached and deleting it
    left the suite green.
    """

    compilers = {"rustc": "rustc 1.96.1 (test)", "bustc": "rustc 1.99.0 (busty compiler 0.1.0)"}

    def artifact(self, rows):
        artifact = {"subject": {"corpus": "conformance/corpus", "sha256": "abc", "cases": len(rows)},
                    "totals": conformance.derive_totals(rows),
                    "categories": conformance.derive_categories(rows), "cases": rows,
                    "compilers": dict(self.compilers)}
        # The floor and the scoreboard are written in one commit, so the gate holds
        # them to each other: a fixture with no `gate` block would fail that rule
        # rather than the rule each test is about.
        artifact["gate"] = conformance.gate_of(self.floor(artifact), artifact["totals"], rows)
        return artifact

    def row(self, case, stdout="x\n", verdict="passed"):
        record = {"status": "ran", "code": None, "stdout": stdout,
                  "stdout_sha256": hashlib.sha256(stdout.encode()).hexdigest(), "exit": 0}
        return {"case": case, "category": "slice", "kind": "pass", "verdict": verdict,
                "rustc": dict(record), "busty": dict(record)}

    def floor(self, artifact, exempt=()):
        """The floor a given artifact meets exactly, so nothing but the rule under test can fail."""
        return {"min_cases": artifact["totals"]["cases"],
                "min_passed": artifact["totals"]["passed"],
                "failed_exempt": list(exempt)}

    def assert_fails_with(self, problems, *fragments):
        self.assertTrue(problems, "the gate passed a difference it is supposed to catch")
        joined = "\n".join(problems)
        for fragment in fragments:
            self.assertIn(fragment, joined, problems)

    def test_the_measurement_fields_cover_the_artifact(self):
        """A key added to the artifact later must not fall silently out of `changed`."""
        with open(ARTIFACT, encoding="utf-8") as f:
            artifact = json.load(f)
        # `promoted` is the cases *this run* promoted, written only by a run that promoted
        # something (`promote_outgrown`). Naming it as a property of the run and not a
        # measurement is forced by its own construction: a later artifact with nothing to
        # promote does not carry the key at all, so comparing it would make `changed` true
        # for every hour after a promotion and commit a restamp nobody asked for. What a
        # promotion really changes is the row's `kind`, and that is inside `cases`.
        run_only = {"host", "binary", "measured_at", "run_s", "notes", "gate", "ok", "problems", "changed",
                    "reference", "stale", "mutations_caught", "promoted"}
        unclassified = set(artifact) - set(conformance.MEASUREMENT) - run_only
        self.assertEqual(unclassified, set(),
                         "these artifact keys are neither compared by `same_measurement` nor named as a property "
                         "of the run: %s" % sorted(unclassified))

    def test_a_restamped_artifact_is_not_a_change(self):
        """The writer runs hourly; restamping alone must not be a commit."""
        live = self.artifact([self.row("a")])
        restamped = dict(live, host="elsewhere", measured_at="2026-12-08T14:08:00Z", run_s=99.0)
        self.assertTrue(conformance.same_measurement(live, restamped))
        restamped["totals"] = dict(live["totals"], passed=0)
        self.assertFalse(conformance.same_measurement(live, restamped))

    def test_the_branch_mode_does_not_compare_the_run_to_the_record(self):
        """The mode CI uses on a pull request: a branch that changes one verdict is not stale.

        Asking a branch for the writer's row-by-row agreement is what put `--write`
        in every branch's diff, and what made any two branches that changed a case
        conflict.
        """
        live = self.artifact([self.row("a"), self.row("b")])
        committed = self.artifact([self.row("a", verdict="refused"), self.row("b")])
        # The floor and the committed scoreboard are written in one commit, so they
        # agree with each other; only the live run differs, which is the branch.
        floor = self.floor(committed)
        self.assertTrue(conformance.gate(live, committed, floor, fresh=True),
                        "the writer's mode has to fail this")
        self.assertEqual(conformance.gate(live, committed, floor, fresh=False), [])

    def test_the_branch_mode_still_fails_a_record_that_does_not_render(self):
        """A fabricated scoreboard has to be rendered into the block as well."""
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        page = conformance.page_with(open(PAGE, encoding="utf-8").read(), conformance.render(committed))
        self.assertEqual(conformance.gate(live, committed, self.floor(live), fresh=False, page_text=page), [])
        # A second artifact whose totals the block publishes differently: the page
        # shows one case and this one holds two.
        other = self.artifact([self.row("a"), self.row("b")])
        problems = conformance.gate(live, other, self.floor(other), fresh=False, page_text=page)
        self.assertTrue(any("does not render" in problem for problem in problems), problems)

    def test_the_branch_mode_fails_totals_that_are_not_the_rows(self):
        """The pair's own arithmetic, which no branch may make untrue."""
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["totals"] = dict(committed["totals"], cases=999, passed=999)
        page = conformance.page_with(open(PAGE, encoding="utf-8").read(),
                                     conformance.render(self.artifact([self.row("a")])))
        problems = conformance.gate(live, committed, self.floor(committed), fresh=False, page_text=page)
        self.assert_fails_with(problems, "the committed scoreboard's totals say 999 cases")

    def test_a_matching_run_passes(self):
        live = self.artifact([self.row("a"), self.row("b")])
        self.assertEqual(conformance.gate(live, live, self.floor(live)), [])

    def test_a_tampered_row_fails_even_with_the_totals_unmoved(self):
        live = self.artifact([self.row("a"), self.row("b")])
        committed = self.artifact([self.row("a"), self.row("b")])
        committed["cases"][0]["busty"]["stdout"] = "TAMPERED\n"
        committed["cases"][0]["busty"]["stdout_sha256"] = hashlib.sha256(b"TAMPERED\n").hexdigest()
        self.assertEqual(live["totals"], committed["totals"])
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)),
                               "a differs from the committed scoreboard on `busty.stdout`", "re-run `--write`")

    def test_a_tampered_rendering_fails_even_when_its_hash_agrees(self):
        """The published sentence is a column too: rewrite it and leave the sha alone."""
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["cases"][0]["busty"]["stdout"] = "TAMPERED\n"
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)),
                               "a differs from the committed scoreboard on `busty.stdout`")

    def test_a_moved_exemption_is_a_moved_floor(self):
        """The field that moves when an exemption is retired is part of the floor."""
        live = self.artifact([self.row("a"), self.row("b")])
        committed = self.artifact([self.row("a"), self.row("b")])
        floor = self.floor(committed)
        live["gate"] = conformance.gate_of(floor, live["totals"], live["cases"])
        committed["gate"] = dict(conformance.gate_of(floor, committed["totals"], committed["cases"]))
        committed["gate"]["failed_exempt"] = ["b"]
        self.assert_fails_with(conformance.gate(live, committed, floor), "after the floor moved")

    def test_a_live_regression_is_not_reported_as_a_moved_floor(self):
        """'re-run `--write`' is the one instruction that would commit a regression."""
        live = self.artifact([self.row("a"), self.row("b", verdict="failed")])
        committed = self.artifact([self.row("a"), self.row("b")])
        floor = self.floor(committed)
        live["gate"] = conformance.gate_of(floor, live["totals"], live["cases"])
        committed["gate"] = conformance.gate_of(floor, committed["totals"], committed["cases"])
        problems = conformance.gate(live, committed, floor)
        self.assertTrue(any("stopped meeting `floor.json`" in problem for problem in problems), problems)
        self.assertFalse(any("after the floor moved" in problem for problem in problems), problems)

    def test_the_writer_mode_flag_is_not_a_stale_row(self):
        """`tight` says which mode wrote the block, not what the run observed.

        A written record carries `tight: true` and a gating run carries `false` by
        construction, so comparing it reported a stale row on a tree whose record
        matched it exactly — and the sentence it printed sent the reader to
        `floor.json`, which had not moved.
        """
        live = self.artifact([self.row("a"), self.row("b")])
        committed = self.artifact([self.row("a"), self.row("b")])
        floor = self.floor(committed)
        live["gate"] = conformance.gate_of(floor, live["totals"], live["cases"])
        committed["gate"] = conformance.gate_of(floor, committed["totals"], committed["cases"], tight=True)
        self.assertFalse(live["gate"]["tight"])
        self.assertTrue(committed["gate"]["tight"])
        self.assertEqual(conformance.stale_records(live, committed), [])

    def test_a_gate_block_that_really_differs_still_names_the_field(self):
        """Silencing `tight` must not silence the rest of the block."""
        live = self.artifact([self.row("a"), self.row("b")])
        committed = self.artifact([self.row("a"), self.row("b")])
        floor = self.floor(committed)
        live["gate"] = conformance.gate_of(floor, live["totals"], live["cases"])
        committed["gate"] = conformance.gate_of(floor, committed["totals"], committed["cases"], tight=True)
        committed["gate"]["slack"] = {"cases": 1, "passed": 1}
        problems = conformance.stale_records(live, committed)
        self.assertTrue(problems, "a differing `gate` field was not reported")
        self.assertIn("`slack`", "\n".join(problems))
        self.assertFalse(any("floor" in problem for problem in problems), problems)

    def test_a_tampered_rustc_exit_fails_the_gate(self):
        """`_row_fingerprint` covers the rustc half too, and the sha alone would not see this."""
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["cases"][0]["rustc"]["exit"] = 7
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)),
                               "a differs from the committed scoreboard on `rustc.exit`")

    def test_a_tampered_rustc_code_fails_the_gate(self):
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["cases"][0]["rustc"]["code"] = "E0999"
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)),
                               "a differs from the committed scoreboard on `rustc.code`")

    def test_two_cases_swapping_verdicts_fails_with_the_totals_unmoved(self):
        live = self.artifact([self.row("a"), self.row("b", verdict="refused")])
        committed = self.artifact([self.row("a", verdict="refused"), self.row("b")])
        self.assertEqual(live["totals"], committed["totals"])
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)),
                               "a differs from the committed scoreboard on `verdict`",
                               "b differs from the committed scoreboard on `verdict`")

    def test_a_false_rustc_column_fails_the_gate(self):
        """The row is both compilers: the first fingerprint compared the busty half only."""
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["cases"][0]["rustc"]["stdout_sha256"] = hashlib.sha256(b"TAMPERED-RUSTC\n").hexdigest()
        committed["cases"][0]["rustc"]["exit"] = 42
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)),
                               "a differs from the committed scoreboard on `rustc.stdout_sha256`, `rustc.exit`")

    def test_a_row_that_differs_on_the_reference_side_names_no_write(self):
        """A reference that decides a case differently is a corpus decision, not a `--write`."""
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["cases"][0]["rustc"]["exit"] = 7
        problems = conformance.gate(live, committed, self.floor(live))
        joined = "\n".join(problems)
        self.assertIn("not a `--write` decision", joined, problems)
        self.assertNotIn("re-run `--write`", joined, problems)

    def test_gate_text_names_the_reference_it_used(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            conformance.report(True, [], extra={"reference": {"recorded": "rustc 1.96.1", "live": "rustc 1.100.1",
                                                              "same": False}}, text=True)
        printed = out.getvalue()
        self.assertIn("recorded rustc 1.96.1", printed)
        self.assertIn("live rustc 1.100.1", printed)
        self.assertIn("a different rustc", printed)

    def test_gate_text_names_the_reference_through_main(self):
        """`report()` printing it is not the same as `main()` passing it.

        Both of `main()`'s inputs are stubbed, not just the measurement: `--gate`
        also reads master's scoreboard and floor out of git, so without this the
        test's verdict depends on which refs the checkout carries — and it failed on
        a pull request where the same file is trivially present on master. The claim
        is about the path from `main` to the report, and that path does not need a
        git ref to be exercised.
        """
        with open(ARTIFACT) as f:
            recorded = json.load(f)
        # The record this test replays is whatever master's artifact is, and a record
        # written before the artifact carried a `binary` block has none: the gate now
        # refuses that, so the fixture states the block the script writes.
        recorded["binary"] = {"path": "compiler/target/debug/bustc", "md5": "0" * 32,
                              "written": "2026-12-15T00:00:00Z",
                              "newest_source": "2026-12-14T00:00:00Z", "stale": False}
        real_measure, real_master = conformance.measure, conformance.master_text
        conformance.measure = lambda *a, **k: json.loads(json.dumps(recorded))

        def from_tree(path, ref="origin/master"):
            with open(os.path.join(ROOT, path), encoding="utf-8") as f:
                return f.read()

        conformance.master_text = from_tree
        out = io.StringIO()
        try:
            with contextlib.redirect_stdout(out):
                code = conformance.main(["--gate", "--text"])
        finally:
            conformance.measure = real_measure
            conformance.master_text = real_master
        self.assertEqual(code, 0, out.getvalue())
        self.assertIn("reference: recorded", out.getvalue())

    def test_run_text_counts_the_promoted_pass(self):
        """11 byte-for-byte + 3 diagnostic + 1 promoted is 15 passed, and the line says so."""
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        artifact["totals"].update({"passed": 15, "passed_behaviour": 11, "passed_diagnostic": 3,
                                   "passed_promoted": 1, "refused": 16, "failed": 0, "cases": 31})
        real_measure = conformance.measure
        conformance.measure = lambda *a, **k: json.loads(json.dumps(artifact))
        out = io.StringIO()
        try:
            with contextlib.redirect_stdout(out):
                code = conformance.main(["--run", "--text"])
        finally:
            conformance.measure = real_measure
        self.assertEqual(code, 0, out.getvalue())
        self.assertIn("11 byte-for-byte, 3 diagnostic, 1 promoted", out.getvalue())

    def test_a_second_block_names_the_page_under_check(self):
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        with open(PAGE) as f:
            page = f.read()
        doubled = page + "\n" + page[page.find(conformance.BEGIN):page.find(conformance.END) + len(conformance.END)]
        problems = conformance.check(doubled, artifact, floor={"min_cases": 0, "min_passed": 0, "failed_exempt": []},
                                     page_path="docs/other.md")
        self.assertTrue(any(problem.startswith("docs/other.md carries") for problem in problems), problems)

    def test_text_mode_prints_a_problem_once(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            conformance.report(False, ["first problem", "second problem"], text=True)
        printed = out.getvalue()
        self.assertEqual(printed.count("first problem"), 1, printed)
        self.assertEqual(printed.count("second problem"), 1, printed)

    def test_a_promoted_row_is_told_to_promote_not_to_rewrite(self):
        """`--write` cannot clear a promotion: the message must not send an operator there."""
        live = self.artifact([self.row("a")])
        live["cases"][0]["promote"] = True
        committed = self.artifact([self.row("a")])
        committed["cases"][0]["busty"]["stdout"] = "TAMPERED\n"
        problems = conformance.gate(live, committed, self.floor(live))
        joined = "\n".join(problems)
        self.assertIn("promote it to `pass`", joined, problems)
        self.assertNotIn("re-run `--write`", joined, problems)

    def test_a_floor_at_another_path_is_named_by_its_path(self):
        why = conformance.gate_of({"min_cases": None, "min_passed": 1, "failed_exempt": []},
                                  {"cases": 31, "passed": 15, "refused": 16, "failed": 0},
                                  [], "/scratch/other-floor.json")["reasons"]
        self.assertTrue(any(reason.startswith("/scratch/other-floor.json declares") for reason in why), why)

    def test_an_artifact_at_another_path_is_named_by_its_path(self):
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        artifact["totals"]["cases"] = 0
        with self.assertRaises(conformance.NoArtifact) as raised:
            conformance.require_artifact(artifact, "/scratch/other.json")
        self.assertIn("/scratch/other.json records no case", str(raised.exception))

    def test_a_category_that_moved_fails_the_gate(self):
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["cases"][0]["category"] = "items"
        committed["categories"] = conformance.derive_categories(committed["cases"])
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)), "category table")

    def test_a_kind_that_moved_fails_the_gate(self):
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["cases"][0]["kind"] = "error"
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)),
                               "a differs from the committed scoreboard on `kind`")

    def test_a_bustc_the_committed_scoreboard_did_not_use_fails_the_gate(self):
        """The compiler under test is built from this commit, so its identity must agree."""
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["compilers"]["bustc"] = "rustc 9.9.9 (some other compiler)"
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)), "bustc")

    def test_a_different_reference_rustc_fails_the_gate(self):
        """The record names 1.100.1 and this host ran 1.96.1: the gate refuses it.

        This was `…_is_recorded_and_not_fatal`: the version was printed beside the
        verdict and read by nothing, so every row the gate re-derived was a comparison
        against a compiler the record did not describe. It is now the failure it always
        described, and the message names both versions and the rows it reaches without
        naming a fix — re-recording and pinning are a decision, not a repair.
        """
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["compilers"]["rustc"] = "rustc 1.100.1 (a newer reference)"
        problems = conformance.gate(live, committed, self.floor(live))
        joined = "\n".join(problems)
        self.assertIn("the reference compiler here is 'rustc 1.96.1 (test)'", joined, problems)
        self.assertIn("records 'rustc 1.100.1 (a newer reference)'", joined, problems)
        self.assertIn("re-derives the reference side of 1 recorded row", joined, problems)
        self.assertNotIn("re-run `--write`", joined, problems)

    def test_a_branch_s_corpus_that_outgrew_the_record_is_measured_and_not_failed(self):
        """`#1044`: a branch may not write the record, so its excess cases are owed, not red.

        The corpus is 1841 cases and master's record is 1840 rows, which every
        case-adding pull request in the queue read as a failure on nothing else.
        """
        live = self.artifact([self.row("a"), self.row("b"), self.row("c")])
        committed = self.artifact([self.row("a")])
        # The record's own floor, because the rungs are master's and a branch's growth
        # is what a minimum absorbs: a floor derived from the branch would fail here for
        # the rung and not for the count this test is about.
        problems = conformance.gate(live, committed, self.floor(committed), fresh=False)
        self.assertEqual(problems, [])
        self.assertEqual(conformance.unrecorded_cases(live, committed), ["b", "c"])

    def test_master_s_corpus_that_outgrew_the_record_fails_the_gate(self):
        """The other side of the same count: on master a stalled writer is visible.

        Same gap, same numbers, opposite verdict — which is the whole rule. `#999`
        closed the silence here and a fix that tolerated the excess everywhere would
        reopen it.
        """
        live = self.artifact([self.row("a"), self.row("b"), self.row("c")])
        committed = self.artifact([self.row("a")])
        problems = conformance.gate(live, committed, self.floor(committed), fresh=False, on_master=True)
        joined = "\n".join(problems)
        self.assertIn("holds 3 cases and conformance/scoreboard.json on origin/master records 1 row", joined,
                      problems)
        self.assertIn("the 2 cases the record does not name are measured and no rule holds them", joined, problems)
        self.assertIn("this head is the revision the writer records", joined, problems)

    def test_a_push_to_the_trunk_reports_the_gap_rather_than_failing_it(self):
        """The same numbers, one lane further in: the trunk's `push` reports, it does not fail.

        A `push` to master is not the writer's lane either, so failing it for a row no
        change set can add reddened the required check within minutes of every landing —
        a red that meant "the norm" rather than "a signal". The count stays in the
        artifact as `unrecorded`, and the rule the change set *can* break keeps failing:
        the same call without `lag_fails` is red, which is what every other event gets.
        """
        live = self.artifact([self.row("a"), self.row("b"), self.row("c")])
        committed = self.artifact([self.row("a")])
        floor = self.floor(committed)
        problems = conformance.gate(live, committed, floor, fresh=False, on_master=True, lag_fails=False)
        self.assertEqual(problems, [], problems)
        self.assertEqual(conformance.unrecorded_cases(live, committed), ["b", "c"])
        self.assertTrue(conformance.gate(live, committed, floor, fresh=False, on_master=True))

    def test_the_push_lane_is_read_from_the_event_and_not_from_the_tree(self):
        """`GITHUB_EVENT_NAME` is the lane; absent, the stricter rule holds.

        A push to master and a checkout of master are the same commits, so the tree
        cannot answer this — and a person running the gate by hand must not inherit a
        tolerance it was never granted.
        """
        real = os.environ.get("GITHUB_EVENT_NAME")
        try:
            for event, expected in (("push", True), ("pull_request", False), ("schedule", False), (None, False)):
                if event is None:
                    os.environ.pop("GITHUB_EVENT_NAME", None)
                else:
                    os.environ["GITHUB_EVENT_NAME"] = event
                self.assertIs(conformance.trunk_push(), expected, event)
        finally:
            os.environ.pop("GITHUB_EVENT_NAME", None)
            if real is not None:
                os.environ["GITHUB_EVENT_NAME"] = real

    def test_the_master_red_says_whose_it_is_and_names_the_open_record(self):
        """The trunk's `record_covers_corpus` red is the writer's, and it says so.

        On 18 Dec this sentence was six cases and six hours, and three threads went
        looking for the defect in their own diffs because nothing in it said that a
        change set cannot produce this red. The pull request that carries the repair is
        named when one is open, and the branch when none is.
        """
        live = self.artifact([self.row("a"), self.row("b"), self.row("c")])
        committed = self.artifact([self.row("a")])
        floor = self.floor(committed)
        with_pr = conformance.gate(live, committed, floor, fresh=False, on_master=True,
                                   writer="#1390 on `f0074ce6a`")
        joined = "\n".join(with_pr)
        self.assertIn("This is the record's red and not this change set's", joined, with_pr)
        self.assertIn("reads them as `unrecorded`, which no rule here fails", joined, with_pr)
        self.assertIn("open at #1390 on `f0074ce6a`", joined, with_pr)
        without = "\n".join(conformance.gate(live, committed, floor, fresh=False, on_master=True,
                                             writer=""))
        self.assertIn("No record pull request is open", without)
        self.assertIn("gh pr list --head capy/derive --state open", without)

    def test_a_lane_that_could_not_ask_does_not_say_no_record_is_open(self):
        """`""` is GitHub's answer and `None` is no answer, and the sentence tells them apart.

        The `selftest` lane runs with `contents: read` and no `pull-requests` scope, so
        `gh pr list --head capy/derive` is refused on every master push. On 19 Dec the
        trunk read "No record pull request is open" while `capy/derive` sat open at
        #1453, and two threads went back to re-derive a record that already had a repair
        in flight. The absence matters as much as the sentence: a test that only checks
        the new wording passes while the old one is still reachable.
        """
        live = self.artifact([self.row("a"), self.row("b"), self.row("c")])
        committed = self.artifact([self.row("a")])
        floor = self.floor(committed)
        unasked = "\n".join(conformance.gate(live, committed, floor, fresh=False, on_master=True))
        self.assertIn("could not ask GitHub whether a record pull request is open", unasked)
        self.assertIn("`gh pr list --head capy/derive --state open`", unasked)
        self.assertNotIn("No record pull request is open", unasked)
        asked_none = "\n".join(conformance.gate(live, committed, floor, fresh=False, on_master=True,
                                                writer=""))
        self.assertNotIn("could not ask GitHub", asked_none)

    def test_the_record_lookup_answers_none_when_it_cannot_read_github(self):
        """The reader under it: a refused `gh` is `None`, an empty answer is `""`."""
        class Done:
            def __init__(self, rc, out):
                self.returncode, self.stdout = rc, out

        real = conformance.subprocess.run
        try:
            for rc, out in ((1, ""), (0, "not json"), (0, '{"a": 1}'), (0, '[{"number": ""}]')):
                conformance.subprocess.run = lambda *a, **k: Done(rc, out)
                self.assertIsNone(conformance.writer_pull_request(), (rc, out))
            conformance.subprocess.run = lambda *a, **k: Done(0, "[]")
            self.assertEqual(conformance.writer_pull_request(), "")
            conformance.subprocess.run = lambda *a, **k: Done(0, '[{"number": 1453, "headRefOid": "14d833c0aa"}]')
            self.assertEqual(conformance.writer_pull_request(), "#1453 on `14d833c0a`")
        finally:
            conformance.subprocess.run = real

    def test_a_record_that_names_a_case_the_corpus_lost_fails_the_gate(self):
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a"), self.row("b")])
        problems = conformance.gate(live, committed, self.floor(live), fresh=False)
        self.assert_fails_with(problems, "holds 1 case and", "records 2 rows",
                               "the record names 1 case the corpus does not hold")

    def test_a_record_that_is_the_corpus_passes(self):
        """The count rule in the other direction: equal sets do not fail by being equal."""
        live = self.artifact([self.row("a"), self.row("b")])
        self.assertEqual(conformance.gate(live, live, self.floor(live), fresh=False), [])

    def test_a_rung_the_committed_scoreboard_does_not_hold_fails_the_gate(self):
        live = self.artifact([self.row("a")])
        committed = self.artifact([self.row("a")])
        committed["gate"] = {"min_cases": 1, "min_passed": 0, "failed_exempt": [], "ok": True}
        live["gate"] = {"min_cases": 1, "min_passed": 1, "failed_exempt": [], "ok": True}
        self.assert_fails_with(conformance.gate(live, committed, self.floor(live)), "after the floor moved")

    def test_the_gate_applies_the_floor_it_is_given(self):
        """Delete the `gate_of` call in `gate()` and this fails while the rest stays green."""
        live = self.artifact([self.row("a"), self.row("b")])
        floor = self.floor(live)
        floor["min_passed"] = 3
        self.assert_fails_with(conformance.gate(live, live, floor), "the floor is 3")

    def test_a_host_that_could_not_run_the_reference_is_not_a_write(self):
        for status in ("timeout", "unavailable", "unrunnable", "nocode"):
            rows = [{"case": "a", "category": "slice", "kind": "pass", "verdict": "failed", "reason": status,
                     "detail": "the reference rustc %s: …" % status,
                     "rustc": {"status": status, "detail": "…"},
                     "busty": {"status": "refused", "code": "BUSTY002"}}]
            live = self.artifact(rows)
            problems = conformance.gate(live, live, self.floor(live, ["a"]))
            self.assert_fails_with(problems, "measured the host and not the case")

    def test_a_host_that_cannot_build_anything_is_not_a_write(self):
        """A missing `llc` makes every run-expected program fail and the rows blame the compiler."""
        rows = [{"case": "a", "category": "slice", "kind": "pass", "verdict": "failed", "reason": "wrong-code",
                 "detail": "busty refused a program it must compile with 'BUSTY001'",
                 "rustc": {"status": "ran", "detail": ""}, "busty": {"status": "refused", "code": "BUSTY001"}},
                {"case": "b", "category": "items", "kind": "refuse", "verdict": "refused",
                 "rustc": {"status": "refused", "code": "E0601"}, "busty": {"status": "refused", "code": "BUSTY002"}}]
        live = self.artifact(rows)
        self.assertTrue(any("measured the host" in problem for problem in conformance.host_failures(live)))
        linked = self.artifact([{"case": "a", "category": "slice", "kind": "pass", "verdict": "refused",
                                 "rustc": {"status": "ran"}, "busty": {"status": "refused", "code": "BUSTY002"}},
                                {"case": "b", "category": "slice", "kind": "pass", "verdict": "refused",
                                 "rustc": {"status": "ran"}, "busty": {"status": "refused", "code": "BUSTY002"}}])
        self.assertTrue(any("measured the host" in problem for problem in conformance.host_failures(linked)),
                        "a link failure is BUSTY002, which reads refused, and must still refuse the write")
        panicked = self.artifact([{"case": "a", "category": "slice", "kind": "pass", "verdict": "failed",
                                   "reason": "nocode", "rustc": {"status": "ran"},
                                   "busty": {"status": "nocode"}}])
        self.assertTrue(any("measured the host" in problem for problem in conformance.host_failures(panicked)))
        healthy = self.artifact([{"case": "a", "category": "slice", "kind": "pass", "verdict": "passed",
                                  "rustc": {"status": "ran"}, "busty": {"status": "ran"}},
                                 {"case": "b", "category": "slice", "kind": "pass", "verdict": "failed",
                                  "reason": "wrong-code", "rustc": {"status": "ran"},
                                  "busty": {"status": "refused", "code": "BUSTY001"}}])
        self.assertEqual(conformance.host_failures(healthy), [])

    def test_an_error_case_whose_reference_has_no_code_is_not_the_host(self):
        """`include_str!` of a non-UTF-8 file is refused by rustc with no code, and a
        case declares that (`rustc_code = "none"`); the passing row must not read as a
        host that failed to build it. Any other code-less row still does."""
        rows = [{"case": "a", "category": "macros", "kind": "error", "verdict": "passed",
                 "rustc": {"status": "nocode", "detail": "`bad.txt` wasn't a utf-8 file"},
                 "busty": {"status": "refused", "code": "BUSTY002"}},
                {"case": "b", "category": "slice", "kind": "pass", "verdict": "failed", "reason": "nocode",
                 "rustc": {"status": "nocode", "detail": "no linker"},
                 "busty": {"status": "ran"}}]
        live = self.artifact(rows)
        problems = conformance.host_failures(live)
        self.assertEqual(len(problems), 1, problems)
        self.assertTrue(problems[0].startswith("b:"), problems[0])

    def test_a_busty_hang_is_not_reported_as_a_reference_failure(self):
        """The refusal keys on the reference's status, so this toolchain's hang stays its own finding."""
        rows = [{"case": "a", "category": "slice", "kind": "pass", "verdict": "failed", "reason": "timeout",
                 "detail": "the program did not finish",
                 "rustc": {"status": "ran", "detail": ""}, "busty": {"status": "timeout", "detail": ""}}]
        live = self.artifact(rows)
        self.assertEqual(conformance.host_failures(live), [])

    def test_a_case_the_reference_compiler_no_longer_meets_is_not_a_write(self):
        rows = [self.row("a"), {"case": "b", "category": "errors", "kind": "error",
                                "verdict": "failed", "reason": "corpus-invalid",
                                "detail": "rustc rejected with 'E0277'",
                                "rustc": {"status": "refused", "code": "E0277", "stdout": None, "exit": None},
                                "busty": {"status": "refused", "code": "E0580", "stdout": None, "exit": None}}]
        live = self.artifact(rows)
        problems = conformance.gate(live, live, self.floor(live, [{"case": "b", "reason": "corpus-invalid",
                                                                  "why": "test"}]))
        self.assert_fails_with(problems, "corpus decision")


class ArtifactTest(unittest.TestCase):
    """The artifact re-derives from its rows and from floor.json, not from itself."""

    def artifact(self):
        with open(ARTIFACT) as f:
            return json.load(f)

    def page(self):
        with open(PAGE) as f:
            return f.read()

    def floor(self):
        with open(os.path.join(ROOT, "conformance", "floor.json")) as f:
            return json.load(f)

    def test_a_second_copy_of_the_block_fails_the_check(self):
        page = self.page()
        problems = conformance.check(page + "\n" + page, self.artifact(), floor=self.floor())
        self.assertTrue(any("conformance blocks" in problem for problem in problems), problems)

    def test_an_artifact_whose_notes_moved_fails_the_check(self):
        """`notes` is published, so it is gated like every other published field."""
        artifact = self.artifact()
        artifact["notes"] = "the old sentence"
        problems = conformance.check(self.page(), artifact, floor=self.floor())
        self.assertTrue(any("`notes`" in problem for problem in problems), problems)

    def test_a_phantom_row_fails_the_check(self):
        """A row the corpus does not hold re-derives every total, category and gate
        entry happily — the row set itself has to be compared, both ways."""
        artifact = self.artifact()
        rows = artifact["cases"]
        rows[0] = dict(rows[0], case=os.path.join("conformance", "corpus", "slice", "phantom.rs"))
        artifact["totals"] = conformance.derive_totals(rows)
        artifact["categories"] = conformance.derive_categories(rows)
        page = conformance.page_with(self.page(), conformance.render(artifact))
        problems = conformance.check(page, artifact, floor=self.floor())
        self.assertTrue(any("which the corpus does not hold" in problem for problem in problems), problems)
        self.assertTrue(any("has no row for it" in problem for problem in problems), problems)

    def test_a_corpus_path_the_artifact_names_is_the_one_checked(self):
        """`--corpus` is public, so the published path has to be the one that was read."""
        artifact = self.artifact()
        artifact["subject"]["corpus"] = "conformance/corpus-hello"
        problems = conformance.check(self.page(), artifact, floor=self.floor())
        self.assertTrue(any("names its corpus" in problem for problem in problems), problems)

    def test_the_block_says_which_kind_a_refusal_is_a_pass_for(self):
        """Two `error` rows pass by being refused; the sentence must not call that a bug."""
        text = " ".join(conformance.render(self.artifact()).split())
        self.assertIn("A `pass` case that busty compiles into a different program", text)
        self.assertIn("an `error` case is the one place a refusal is a pass", text)

    def test_a_published_rung_that_moves_fails_the_check(self):
        for field in ("min_passed", "min_cases"):
            artifact = self.artifact()
            artifact["gate"][field] -= 1
            problems = conformance.check(self.page(), artifact, floor=self.floor())
            self.assertTrue(any(field in problem for problem in problems), (field, problems))

    def test_a_published_floor_verdict_that_moves_fails_the_check(self):
        artifact = self.artifact()
        artifact["gate"]["ok"] = not artifact["gate"]["ok"]
        problems = conformance.check(self.page(), artifact, floor=self.floor())
        self.assertTrue(any("floor is" in problem for problem in problems), problems)

    def test_a_published_exemption_that_moves_fails_the_check(self):
        """The list the page prints is the floor's, not a field of the artifact."""
        artifact = self.artifact()
        artifact["gate"]["failed_exempt"] = ["conformance/corpus/slice/hello.rs"]
        problems = conformance.check(self.page(), artifact, floor=self.floor())
        self.assertTrue(any("exemptions" in problem for problem in problems), problems)

    def test_a_published_refusal_exemption_that_moves_fails_the_check(self):
        """Deleting `check`'s refusal-exemption comparison leaves this green, so it is the test."""
        artifact = self.artifact()
        artifact["gate"]["refused_exempt"] = ["conformance/corpus/slice/hello.rs"]
        problems = conformance.check(self.page(), artifact, floor=self.floor())
        self.assertTrue(any("refusal exemptions" in problem for problem in problems), problems)

    def test_a_pass_split_that_does_not_add_up_fails_the_check(self):
        artifact = self.artifact()
        artifact["totals"]["passed_behaviour"] += 1
        problems = conformance.check(self.page(), artifact, floor=self.floor())
        self.assertTrue(any("behaviour" in problem for problem in problems), problems)

    def test_a_total_that_moves_fails_the_check(self):
        artifact = self.artifact()
        artifact["totals"]["refused"] -= 1
        problems = conformance.check(self.page(), artifact, floor=self.floor())
        self.assertTrue(any("refused" in problem for problem in problems), problems)

    def test_a_category_table_that_moves_fails_the_check(self):
        artifact = self.artifact()
        artifact["categories"][0]["passed"] += 1
        problems = conformance.check(self.page(), artifact, floor=self.floor())
        self.assertTrue(any("category table" in problem for problem in problems), problems)

    def test_a_row_whose_fields_are_not_strings_is_not_an_artifact(self):
        """A hand-resolved conflict in the scoreboard must not crash the check."""
        artifact = self.artifact()
        artifact["cases"][0]["category"] = 1
        with self.assertRaises(conformance.NoArtifact):
            conformance.require_artifact(artifact)

    def test_an_artifact_row_that_is_not_a_row_is_exit_4(self):
        for mutator in (lambda a: a["totals"].pop("passed"),
                        lambda a: a["totals"].__setitem__("passed", "10"),
                        lambda a: a["cases"][0].__setitem__("kind", "wat"),
                        lambda a: a["cases"][0].pop("verdict")):
            artifact = self.artifact()
            mutator(artifact)
            with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
                json.dump(artifact, f)
                path = f.name
            try:
                result = run("--check", "--artifact", path)
            finally:
                os.unlink(path)
            self.assertEqual(result.returncode, 4, result.stdout + result.stderr)

    def test_json_that_is_not_an_object_is_exit_4_not_a_traceback(self):
        """`[]`, `null` and `"x"` all parse, and every reader here starts with `.get`."""
        for document in ("[]", "null", '"x"'):
            with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
                f.write(document)
                path = f.name
            try:
                result = run("--check", "--artifact", path)
            finally:
                os.unlink(path)
            self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
            self.assertIn("one JSON object", result.stdout, result.stdout + result.stderr)

    def test_an_artifact_that_exempts_floor_shaped_entries_is_not_an_artifact(self):
        """The floor's shape is a list of objects; the artifact's is a list of names."""
        artifact = self.artifact()
        artifact["gate"]["failed_exempt"] = [{"case": "a", "reason": "mismatch"},
                                             {"case": "b", "reason": "mismatch"}]
        with self.assertRaises(conformance.NoArtifact):
            conformance.require_artifact(artifact)

    def test_a_subject_without_a_corpus_path_is_not_an_artifact(self):
        """`render()` prints `subject.corpus`, so the validator has to require it."""
        artifact = self.artifact()
        artifact["subject"].pop("corpus")
        with self.assertRaises(conformance.NoArtifact):
            conformance.require_artifact(artifact)

    def test_a_row_whose_observation_is_not_an_object_is_not_an_artifact(self):
        """`_row_fingerprint` reads `rustc`/`busty` as objects; a string there crashed `--gate`."""
        for mutator in (lambda a: a["cases"][0].__setitem__("busty", "ran"),
                        lambda a: a["cases"][0].__setitem__("rustc", ["ran"])):
            artifact = self.artifact()
            mutator(artifact)
            with self.assertRaises(conformance.NoArtifact):
                conformance.require_artifact(artifact)

    def test_a_gate_block_that_is_not_a_gate_block_is_not_an_artifact(self):
        artifact = self.artifact()
        artifact["gate"].pop("min_cases")
        with self.assertRaises(conformance.NoArtifact):
            conformance.require_artifact(artifact)

    def test_gate_rejects_a_broken_committed_scoreboard_before_it_measures(self):
        """`--gate` validates the committed scoreboard first, so this holds with nothing built."""
        artifact = self.artifact()
        artifact["gate"].pop("min_cases")
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(artifact, f)
            path = f.name
        try:
            # The writer's mode reads its own tree's artifact; a branch reads
            # master's, because a branch that had to keep one current is the conflict
            # this arrangement removes.
            result = run("--gate", "--as-writer", "--artifact", path, "--corpus", CORPUS)
        finally:
            os.unlink(path)
        self.assertEqual(result.returncode, 4, result.stdout + result.stderr)


class RegressionsTest(unittest.TestCase):
    """What master's record claims, held at a branch's head.

    A branch's gate reads the floor and the scoreboard out of `origin/master`, so it
    does not need the artifacts in its own tree to be current — which is what made a
    landing invalidate every open branch. What it must still hold is master's
    guarantees, row by row.
    """

    def reference(self):
        rows = [{"case": "a", "verdict": "passed"}, {"case": "b", "verdict": "refused"},
                {"case": "c", "verdict": "failed"}]
        return {"cases": rows, "totals": {"cases": 3, "passed": 1, "refused": 1, "failed": 1}}

    def floor(self):
        return {"min_cases": 2, "min_passed": 1}

    def artifact(self, rows):
        return {"cases": rows,
                "totals": {"cases": len(rows),
                           "passed": sum(1 for row in rows if row["verdict"] == "passed"),
                           "refused": sum(1 for row in rows if row["verdict"] == "refused"),
                           "failed": sum(1 for row in rows if row["verdict"] == "failed")}}

    def test_a_head_that_holds_everything_master_holds_has_no_regression(self):
        problems = conformance.regressions(self.artifact(self.reference()["cases"]), self.reference(),
                                           self.floor())
        self.assertEqual(problems, [])

    def test_a_case_master_passes_and_the_branch_fails_is_a_regression(self):
        rows = [{"case": "a", "verdict": "failed", "detail": "the binary exited 1"},
                {"case": "b", "verdict": "refused"}, {"case": "c", "verdict": "failed"}]
        problems = conformance.regressions(self.artifact(rows), self.reference(), self.floor())
        self.assertTrue(any("a passes on origin/master and is failed here" in problem for problem in problems),
                        problems)

    def test_a_refusal_master_holds_that_became_a_failure_is_a_regression(self):
        rows = [{"case": "a", "verdict": "passed"}, {"case": "b", "verdict": "failed", "detail": "built it"},
                {"case": "c", "verdict": "failed"}]
        problems = conformance.regressions(self.artifact(rows), self.reference(), self.floor())
        self.assertTrue(any("b is refused on origin/master and fails here" in problem for problem in problems),
                        problems)

    def test_a_case_that_vanished_is_a_regression_and_a_shrunk_corpus_too(self):
        rows = [{"case": "b", "verdict": "refused"}, {"case": "c", "verdict": "failed"}]
        problems = conformance.regressions(self.artifact(rows), self.reference(), self.floor())
        self.assertTrue(any("a is in origin/master's scoreboard and not in this head" in problem
                            for problem in problems), problems)

    def test_a_case_the_branch_adds_is_not_a_regression(self):
        rows = self.reference()["cases"] + [{"case": "new", "verdict": "passed"}]
        self.assertEqual(conformance.regressions(self.artifact(rows), self.reference(), self.floor()), [])

    def test_a_run_below_master_floor_is_a_regression(self):
        rows = [{"case": "b", "verdict": "refused"}, {"case": "c", "verdict": "failed"}]
        problems = conformance.regressions(self.artifact(rows), self.reference(),
                                           {"min_cases": 5, "min_passed": 4})
        self.assertTrue(any("the corpus shrank" in problem for problem in problems), problems)


class WiringTest(unittest.TestCase):
    """Which compiler each side is built with is the instrument itself.

    Both sides built with `bustc` would compare the compiler to itself: every total
    unchanged, every verdict still reading right, and a green gate on nothing.
    """

    def test_observe_replaces_rustc_only_for_the_side_it_is_given(self):
        seen = []

        def build(crate_dir, name, rustc=None):
            seen.append(rustc)
            return {"status": "refused", "code": "BUSTY001"}

        original = conformance.build
        conformance.build = build
        try:
            conformance.observe("/crate", "case_x", None)
            conformance.observe("/crate", "case_x", "/build/bustc")
        finally:
            conformance.build = original
        self.assertEqual(seen, [None, "/build/bustc"])


class RenderTest(unittest.TestCase):
    """The published sentences have to add up on their own, whatever the rows say."""

    def artifact(self, behaviour, diagnostic, promoted):
        totals = {"cases": 11, "passed": behaviour + diagnostic + promoted, "refused": 0, "failed": 0,
                  "passed_behaviour": behaviour, "passed_diagnostic": diagnostic, "passed_promoted": promoted}
        rows = [{"case": "c%d" % i, "category": "slice", "kind": "pass", "verdict": "passed"}
                for i in range(totals["passed"])]
        return {"subject": {"corpus": "conformance/corpus", "sha256": "a" * 64, "cases": 11},
                "compilers": {"rustc": "rustc test", "bustc": "rustc test"},
                "totals": totals, "categories": [{"category": "slice", "cases": 11,
                                                  "passed": totals["passed"], "refused": 0, "failed": 0}],
                "cases": rows, "gate": {"min_cases": 11, "min_passed": 10, "failed_exempt": [], "ok": True}}

    def test_a_promoted_pass_is_not_counted_as_one_of_the_two_kinds(self):
        """A promoted row used to render "11 passes are of two kinds: 8 … and 2 …"."""
        text = " ".join(conformance.render(self.artifact(8, 2, 1)).split())
        self.assertIn("Of the 11 passes, 10 are of the two kinds that count", text)
        self.assertIn("and 1 is a refusal the compiler has outgrown", text)
        self.assertNotIn("are of two kinds: 8", text)

    def test_a_count_of_one_does_not_read_as_one_cases(self):
        artifact = self.artifact(0, 0, 0)
        artifact["totals"].update(cases=1, passed=0, refused=1, failed=0)
        artifact["gate"].update(min_cases=1, min_passed=1)
        text = " ".join(conformance.render(artifact).split())
        self.assertIn("Of 1 case, 0 pass, 1 is a refusal and 0 fail.", text)
        self.assertIn("The floor is a minimum of 1 case passing of 1 case in the corpus", text)

    def test_the_failure_count_agrees_with_its_verb(self):
        artifact = self.artifact(0, 0, 0)
        artifact["totals"].update(cases=1, passed=0, refused=0, failed=1)
        artifact["cases"] = []
        self.assertIn("and 1 fails.", conformance.render(artifact))
        artifact["totals"].update(cases=2, failed=2)
        self.assertIn("and 2 fail.", conformance.render(artifact))

    def test_two_promoted_rows_are_two_refusals(self):
        """The first sweep that promotes two cases at once must not read "2 is a refusal"."""
        text = " ".join(conformance.render(self.artifact(8, 2, 2)).split())
        self.assertIn("and 2 are refusals the compiler has outgrown", text)
        self.assertIn("which count as passes and fail the gate until they are promoted", text)

    def test_two_exemptions_read_as_two(self):
        artifact = self.artifact(8, 2, 0)
        artifact["gate"]["failed_exempt"] = ["a.rs", "b.rs"]
        artifact["gate"]["ok"] = False
        text = " ".join(conformance.render(artifact).split())
        self.assertIn("The floor exempts 2 named failures, and only while they fail", text)


class LimitTest(unittest.TestCase):
    """A limit an operator types wrong is an error with a message, not a traceback."""

    def test_a_limit_that_is_not_a_number_is_a_subject_error(self):
        for raw in ("5m", "", "0", "-1"):
            os.environ["CONFORMANCE_BUILD_TIMEOUT_S"] = raw
            try:
                with self.assertRaises(conformance.NoSubject) as caught:
                    conformance._seconds("CONFORMANCE_BUILD_TIMEOUT_S", 180)
            finally:
                del os.environ["CONFORMANCE_BUILD_TIMEOUT_S"]
            self.assertIn("not a", str(caught.exception))

    def test_a_bad_limit_through_the_cli_is_exit_2_with_json(self):
        """With a stub compiler present, so the exit comes from the limit and not from "no bustc"."""
        os.environ["CONFORMANCE_RUN_TIMEOUT_S"] = "5m"
        try:
            with tempfile.TemporaryDirectory() as tmp:
                corpus = os.path.join(tmp, "corpus")
                os.makedirs(os.path.join(corpus, "slice"))
                with open(os.path.join(corpus, "slice", "a.rs"), "w") as f:
                    f.write('// kind = "pass"\n// stdout = "x\\n"\n// exit = 0\n// ---\nfn main() {}\n')
                stub = os.path.join(tmp, "bustc")
                with open(stub, "w") as f:
                    f.write("#!/bin/sh\nexit 1\n")
                os.chmod(stub, 0o755)
                calls = []
                real_build = conformance.build
                conformance.build = lambda *a, **k: calls.append(a) or real_build(*a, **k)
                out = io.StringIO()
                try:
                    with contextlib.redirect_stdout(out):
                        code = conformance.main(["--run", "--corpus", corpus, "--bustc", stub])
                finally:
                    conformance.build = real_build
        finally:
            del os.environ["CONFORMANCE_RUN_TIMEOUT_S"]
        self.assertEqual(code, 2)
        self.assertIn("CONFORMANCE_RUN_TIMEOUT_S", out.getvalue())
        self.assertEqual(calls, [], "the limits are resolved before anything is staged or built")

    def test_an_unset_limit_is_the_default_and_a_number_is_taken(self):
        self.assertEqual(conformance._seconds("CONFORMANCE_BUILD_TIMEOUT_S", 180), 180)
        os.environ["CONFORMANCE_BUILD_TIMEOUT_S"] = "600"
        try:
            self.assertEqual(conformance._seconds("CONFORMANCE_BUILD_TIMEOUT_S", 180), 600)
        finally:
            del os.environ["CONFORMANCE_BUILD_TIMEOUT_S"]


class ReferenceRefTest(unittest.TestCase):
    """The base a branch gate reads master's floor from is the base it is testing.

    A pull request is checked out as a merge commit, so `HEAD^1` is the base tip and
    master's floor is read from `--master-ref`. A ref that has fallen behind that base
    gates an older, weaker floor under master's name; the check fires only on a merge
    ref, because on a push to master a lagging `origin/master` is an ordinary shallow
    fetch rather than a different question.
    """

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.root, check=True, capture_output=True,
                              text=True, env=dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@e",
                                                  GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@e")).stdout.strip()

    def repo(self, merge=True, base_state="same"):
        """A repo whose HEAD is the merge ref GitHub builds for a pull request.

        `base_state` moves `origin/master` relative to that merge ref's first parent:
        `same` is a fetched base, `behind` is an older master, `ahead` is a master the
        pull request does not contain.
        """
        self.root = tempfile.mkdtemp(prefix="merge-ref-")
        self.addCleanup(shutil.rmtree, self.root, True)
        subprocess.run(["git", "init", "-q", "-b", "master"], cwd=self.root, check=True, capture_output=True)
        self.git("commit", "-q", "--allow-empty", "-m", "ancient")
        ancient = self.git("rev-parse", "HEAD")
        self.git("commit", "-q", "--allow-empty", "-m", "base")
        base = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "-b", "feature")
        self.git("commit", "-q", "--allow-empty", "-m", "the head")
        head = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "master")
        self.git("commit", "-q", "--allow-empty", "-m", "base advances")
        ahead = self.git("rev-parse", "HEAD")
        if merge:
            tree = self.git("rev-parse", base + "^{tree}")
            merged = self.git("commit-tree", tree, "-p", base, "-p", head, "-m", "merge ref")
            self.git("update-ref", "HEAD", merged)
        else:
            self.git("checkout", "-q", "feature")
        self.git("update-ref", "refs/remotes/origin/master",
                 {"same": base, "behind": ancient, "ahead": ahead}[base_state])
        return base, ahead

    def test_a_fetched_base_is_the_base(self):
        self.repo(base_state="same")
        self.assertEqual(conformance.stale_base_problems("origin/master", self.root), [])

    def test_a_base_that_fell_behind_the_merge_ref_is_refused(self):
        self.repo(base_state="behind")
        problems = conformance.stale_base_problems("origin/master", self.root)
        self.assertTrue(problems, "a floor read from a base older than the merge ref passed as master's")
        self.assertIn("behind", problems[0])
        self.assertIn("--master-ref HEAD^1", problems[0])

    def test_a_base_that_moved_past_the_merge_ref_is_not_refused(self):
        """Master ahead of the merge ref is a *newer* floor, not a weaker one.

        Refusing it would red every pull request in a repository that lands twenty times
        an hour, which is the false positive this rule must not have — the first version
        of it did, and CI's conformance lane caught it.
        """
        self.repo(base_state="ahead")
        self.assertEqual(conformance.stale_base_problems("origin/master", self.root), [])

    def test_a_push_to_master_is_not_a_merge_ref(self):
        """On a push the base is the checkout itself, and a shallow fetch is not a stale base."""
        self.repo(merge=False, base_state="behind")
        self.assertEqual(conformance.stale_base_problems("origin/master", self.root), [])

    def test_naming_the_merge_base_is_never_stale(self):
        self.repo(base_state="behind")
        self.assertEqual(conformance.stale_base_problems("HEAD^1", self.root), [])

    def test_the_gate_stops_before_measuring_on_a_stale_base(self):
        calls = []
        original = conformance.stale_base_problems, conformance.measure
        conformance.stale_base_problems = lambda ref="origin/master": ["the base moved"]
        conformance.measure = lambda *a, **k: calls.append(1) or {}
        out = io.StringIO()
        try:
            with contextlib.redirect_stdout(out):
                code = conformance.main(["--gate", "--json", "--bustc", sys.executable])
        finally:
            conformance.stale_base_problems, conformance.measure = original
        self.assertEqual(code, 2, "a gate against a stale base exited 0")
        self.assertEqual(calls, [], "the gate measured a corpus before refusing a stale base")

class BinaryTest(unittest.TestCase):
    """Which compiler the verdict is about: a claim the artifact has to carry.

    `binary_identity` was printed by `--text` alone, and CI's conformance lane runs
    `--gate --shard … --json` — so the record a reviewer opens could describe a binary
    older than the newest source in the tree with nothing in it saying which one it was.
    Every artifact carries the block now, and a stale one fails the run rather than being
    a note a reader has to notice.
    """

    def binary(self, **overrides):
        block = {"path": "compiler/target/debug/bustc", "md5": "d41d8cd9",
                 "written": "2026-12-15T03:00:00Z", "newest_source": "2026-12-15T02:00:00Z",
                 "stale": False}
        block.update(overrides)
        return block

    def test_a_fresh_binary_is_not_a_problem(self):
        self.assertEqual(conformance.binary_problems({"binary": self.binary()}), [])

    def test_a_stale_binary_fails_and_names_both_ends(self):
        problems = conformance.binary_problems(
            {"binary": self.binary(stale=True, written="2026-12-15T01:00:00Z",
                                   newest_source="2026-12-15T02:00:00Z")})
        self.assertTrue(problems, "a binary older than the tree it measured passed the gate")
        joined = "\n".join(problems)
        self.assertIn("compiler/target/debug/bustc", joined)
        self.assertIn("2026-12-15T01:00:00Z", joined, problems)
        self.assertIn("2026-12-15T02:00:00Z", joined, problems)

    def test_a_run_that_records_no_binary_is_a_problem(self):
        for artifact in ({}, {"binary": None}, {"binary": {"path": "compiler/target/debug/bustc"}}):
            with self.subTest(artifact=artifact):
                problems = conformance.binary_problems(artifact)
                self.assertTrue(any("records no `binary`" in problem for problem in problems), problems)

    def live(self, binary):
        stdout = "x\n"
        record = {"status": "ran", "code": None, "stdout": stdout,
                  "stdout_sha256": hashlib.sha256(stdout.encode()).hexdigest(), "exit": 0}
        rows = [{"case": "a", "category": "slice", "kind": "pass", "verdict": "passed",
                 "rustc": dict(record), "busty": dict(record)}]
        return {"tool": "scripts/conformance.py", "interface": "test",
                "subject": {"corpus": "conformance/corpus", "cases": 1, "sha256": "abc"},
                "compilers": {"rustc": "rustc 1.96.1", "bustc": "bustc 0.1"},
                "totals": conformance.derive_totals(rows), "categories": conformance.derive_categories(rows),
                "cases": rows, "notes": conformance.NOTES, "binary": binary}

    def test_the_gate_prints_a_stale_binary_as_a_problem(self):
        """The mode CI runs: JSON, where the note used to not exist at all."""
        artifact = self.live(self.binary(stale=True))
        original = conformance.measure, conformance.gate
        conformance.measure = lambda *a, **k: dict(artifact)
        # The floor and the record's own rules are other tests' subject; this one is
        # about what the gate path does with the binary it was handed.
        conformance.gate = lambda *a, **k: []
        out = io.StringIO()
        try:
            with contextlib.redirect_stdout(out):
                code = conformance.main(["--gate", "--as-writer", "--json"])
        finally:
            conformance.measure, conformance.gate = original
        self.assertEqual(code, 2, "a stale binary exited 0 in the mode CI runs")
        problems = json.loads(out.getvalue())["problems"]


class WriteRefusalTest(unittest.TestCase):
    """`--write` refuses a run whose reference never produced a result, before it writes."""

    def test_write_refuses_a_run_the_reference_could_not_make(self):
        with tempfile.TemporaryDirectory() as tmp:
            page = os.path.join(tmp, "README.md")
            shutil.copy(PAGE, page)
            artifact_path = os.path.join(tmp, "scoreboard.json")
            with open(artifact_path, "w") as f:
                f.write("committed\n")
            artifact = {"subject": {"corpus": "conformance/corpus", "sha256": "a" * 64, "cases": 31},
                        "compilers": {"rustc": "r", "bustc": "b"}, "notes": conformance.NOTES,
                        "totals": {"cases": 31, "passed": 0, "refused": 0, "failed": 31,
                                   "passed_behaviour": 0, "passed_diagnostic": 0, "passed_promoted": 0},
                        "categories": [], "gate": {"min_cases": 31, "min_passed": 0, "failed_exempt": [],
                                                   "ok": False, "reasons": []},
                        "cases": [{"case": "a", "category": "slice", "kind": "pass", "verdict": "failed",
                                   "reason": "nocode", "detail": "…",
                                   "rustc": {"status": "nocode", "detail": "no linker"},
                                   "busty": {"status": "refused", "code": "BUSTY002"}}]}
            real = conformance.measure
            conformance.measure = lambda corpus, bustc: artifact
            try:
                code = conformance.main(["--write", "--as-writer", "--corpus", CORPUS, "--artifact", artifact_path,
                                         "--page", page, "--floor", os.path.join(ROOT, "conformance", "floor.json")])
            finally:
                conformance.measure = real
            self.assertEqual(code, 2)
            with open(artifact_path) as f:
                self.assertEqual(f.read(), "committed\n")

    @unittest.skipUnless(WRITER, "the writer's mode: BUSTY_WRITER is set by the derive workflow")
    def test_write_reports_whether_there_was_anything_to_commit(self):
        """The writer's `changed` has to reach the JSON the workflow reads, not just the artifact."""
        with tempfile.TemporaryDirectory() as tmp:
            page = os.path.join(tmp, "README.md")
            shutil.copy(PAGE, page)
            artifact_path = os.path.join(tmp, "scoreboard.json")
            shutil.copy(ARTIFACT, artifact_path)
            measured = json.load(open(ARTIFACT))
            real = conformance.measure
            conformance.measure = lambda corpus, bustc: json.loads(json.dumps(measured))
            try:
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    code = conformance.main(["--write", "--as-writer", "--json", "--corpus", CORPUS,
                                             "--artifact", artifact_path, "--page", page,
                                             "--floor", os.path.join(ROOT, "conformance", "floor.json")])
            finally:
                conformance.measure = real
            self.assertEqual(code, 0, out.getvalue())
            written = json.loads(out.getvalue())
            self.assertIn("changed", written, "the workflow reads `changed` out of this object")
            self.assertFalse(written["changed"], "an identical measurement is not a change")
            self.assertNotIn("changed", json.load(open(artifact_path)),
                             "`changed` is a property of the run, not of the record")

        # The other direction: one case's stdout moved, so the artifact is a change.
        with tempfile.TemporaryDirectory() as tmp:
            page = os.path.join(tmp, "README.md")
            shutil.copy(PAGE, page)
            artifact_path = os.path.join(tmp, "scoreboard.json")
            shutil.copy(ARTIFACT, artifact_path)
            moved = json.load(open(ARTIFACT))
            moved["cases"][0]["busty"]["stdout"] = "something else\n"
            moved["cases"][0]["busty"]["stdout_sha256"] = hashlib.sha256(b"something else\n").hexdigest()
            real = conformance.measure
            conformance.measure = lambda corpus, bustc: json.loads(json.dumps(moved))
            try:
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    conformance.main(["--write", "--as-writer", "--json", "--corpus", CORPUS,
                                      "--artifact", artifact_path, "--page", page,
                                      "--floor", os.path.join(ROOT, "conformance", "floor.json")])
            finally:
                conformance.measure = real
            self.assertTrue(json.loads(out.getvalue())["changed"],
                            "a case that moved is a change the writer has to commit")

    def test_write_without_the_writer_assertion_refuses_before_measuring(self):
        """One writer, and it says so: a branch that regenerates the artifact is the conflict."""
        with tempfile.TemporaryDirectory() as tmp:
            page = os.path.join(tmp, "README.md")
            shutil.copy(PAGE, page)
            real = conformance.measure

            def measured(*_args, **_kwargs):
                raise AssertionError("`--write` without `--as-writer` measured the corpus")

            conformance.measure = measured
            try:
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    code = conformance.main(["--write", "--corpus", CORPUS, "--artifact",
                                             os.path.join(tmp, "scoreboard.json"), "--page", page,
                                             "--floor", os.path.join(ROOT, "conformance", "floor.json")])
            finally:
                conformance.measure = real
            self.assertEqual(code, 2)
            self.assertIn("scheduled writer", out.getvalue())

    @unittest.skipUnless(WRITER, "the writer's mode: BUSTY_WRITER is set by the derive workflow")
    def test_the_write_retires_a_stale_refusal_exemption_it_measured_dead(self):
        """The regression: master held an exemption #1165 outgrew, and the write refused.

        The only problem in derive run 49845400007's record was the stale entry, so the
        step that would have raised `min_passed` over the case exited 2 and nothing
        landed. The writer retires it now, in the same write, on this run's own evidence.

        `persist` is stubbed out because it needs the artifact and the corpus to agree,
        which only a measurement makes true; the floor is written for real, before it.
        """
        with tempfile.TemporaryDirectory() as tmp:
            page = os.path.join(tmp, "README.md")
            shutil.copy(PAGE, page)
            artifact = json.loads(json.dumps(json.load(open(ARTIFACT))))
            dead = next(row["case"] for row in artifact["cases"]
                        if row["kind"] == "pass" and row["verdict"] == "passed")
            floor = conformance.load_floor()
            floor["min_cases"] = artifact["totals"]["cases"]
            floor["min_passed"] = artifact["totals"]["passed"]
            alive = list(floor.get("refused_exempt") or [])
            floor["refused_exempt"] = alive + [{"case": dead, "code": "BUSTY002",
                                               "phrase": "a variant path", "reason": "a surface it waits on"}]
            floor_path = os.path.join(tmp, "floor.json")
            with open(floor_path, "w", encoding="utf-8") as f:
                json.dump(floor, f)
            real_measure, real_persist = conformance.measure, conformance.persist
            conformance.measure = lambda corpus, bustc: json.loads(json.dumps(artifact))
            conformance.persist = lambda *args, **kwargs: None
            try:
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    code = conformance.main(["--write", "--as-writer", "--json", "--corpus", CORPUS,
                                             "--artifact", os.path.join(tmp, "scoreboard.json"),
                                             "--page", page, "--floor", floor_path])
            finally:
                conformance.measure, conformance.persist = real_measure, real_persist
            self.assertEqual(code, 0, out.getvalue())
            self.assertEqual(json.loads(out.getvalue())["retired"], ["refused_exempt: " + dead])
            written = json.load(open(floor_path))
            self.assertEqual([entry["case"] for entry in written["refused_exempt"]],
                             [entry["case"] for entry in alive], "an entry the run still owes was retired too")
            self.assertEqual(written["min_passed"], artifact["totals"]["passed"])


class WriteTest(unittest.TestCase):
    """`persist()` replaces the artifact and the page together or leaves both alone.

    The artifact used to be written before the page was validated, so a page the
    check rejects cost the committed scoreboard its rows.
    """

    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.page = os.path.join(self.dir, "README.md")
        self.artifact_path = os.path.join(self.dir, "scoreboard.json")
        shutil.copy(PAGE, self.page)
        with open(ARTIFACT) as f:
            self.artifact = json.load(f)

    def tearDown(self):
        shutil.rmtree(self.dir)

    def test_a_page_that_does_not_rederive_leaves_the_artifact_untouched(self):
        with open(self.artifact_path, "w") as f:
            f.write("committed\n")
        broken = json.loads(json.dumps(self.artifact))
        broken["totals"]["cases"] += 1
        problems = conformance.persist(broken, self.page, self.artifact_path, CORPUS,
                                       conformance.load_floor())
        self.assertTrue(problems)
        with open(self.artifact_path) as f:
            self.assertEqual(f.read(), "committed\n")

    def test_a_branch_corpus_ahead_of_the_artifact_cannot_be_persisted(self):
        """The branch-mode outcome, and the reason the writer's tests are the writer's.

        A branch that adds a case holds a corpus master's artifact has no row for, and
        `persist` is the writer's: it refuses, and neither file moves. So a branch
        cannot quietly publish a measurement of a corpus nobody measured — which is
        the conflict #112 exists to remove, asserted from the side a branch sees.
        """
        corpus = os.path.join(self.dir, "corpus")
        shutil.copytree(CORPUS, corpus)
        with open(os.path.join(corpus, "slice", "branch_only.rs"), "w", encoding="utf-8") as f:
            f.write('// kind = "pass"\n// stdout = "branch\\n"\n// exit = 0\n// ---\nfn main() {}\n')
        with open(self.artifact_path, "w") as f:
            f.write("committed\n")
        before = open(self.page, encoding="utf-8").read()
        problems = conformance.persist(self.artifact, self.page, self.artifact_path, corpus,
                                       conformance.load_floor())
        self.assertTrue(problems, "a corpus master has not measured was persisted")
        self.assertTrue(any("has no row for" in problem for problem in problems), problems)
        with open(self.artifact_path) as f:
            self.assertEqual(f.read(), "committed\n")
        self.assertEqual(open(self.page, encoding="utf-8").read(), before)

    @unittest.skipUnless(WRITER, "the writer's mode: BUSTY_WRITER is set by the derive workflow")
    def test_a_page_that_cannot_be_written_leaves_the_artifact_alone(self):
        """Both files move into place together, or neither does."""
        if os.geteuid() == 0:
            self.skipTest("a root process can write into a directory it has no permission on")
        locked = os.path.join(self.dir, "locked")
        os.makedirs(locked)
        page = os.path.join(locked, "README.md")
        shutil.copy(PAGE, page)
        with open(self.artifact_path, "w") as f:
            f.write("committed\n")
        os.chmod(locked, 0o555)
        try:
            problems = conformance.persist(self.artifact, page, self.artifact_path, CORPUS,
                                           conformance.load_floor())
        finally:
            os.chmod(locked, 0o755)
        self.assertTrue(problems)
        self.assertIn("as a pair", problems[0])
        with open(self.artifact_path) as f:
            self.assertEqual(f.read(), "committed\n")

    @unittest.skipUnless(WRITER, "the writer's mode: BUSTY_WRITER is set by the derive workflow")
    def test_an_artifact_that_cannot_be_replaced_puts_the_page_back(self):
        """Two renames cannot be atomic, so the second one failing restores the first."""
        with open(self.artifact_path, "w") as f:
            f.write("committed\n")
        before = open(self.page, encoding="utf-8").read()
        real = conformance.os.replace

        def replace(src, dst):
            if dst == self.artifact_path:
                raise OSError(28, "No space left on device")
            return real(src, dst)

        conformance.os.replace = replace
        try:
            problems = conformance.persist(self.artifact, self.page, self.artifact_path, CORPUS,
                                           conformance.load_floor())
        finally:
            conformance.os.replace = real
        self.assertTrue(problems)
        self.assertIn("put back", problems[0])
        self.assertEqual(open(self.page, encoding="utf-8").read(), before)
        with open(self.artifact_path) as f:
            self.assertEqual(f.read(), "committed\n")

    def test_a_page_that_cannot_be_read_is_a_report_not_a_traceback(self):
        problems = conformance.persist(self.artifact, os.path.join(self.dir, "nope.md"),
                                       self.artifact_path, CORPUS, conformance.load_floor())
        self.assertTrue(problems)
        self.assertIn("cannot be read", problems[0])

    @unittest.skipUnless(WRITER, "the writer's mode: BUSTY_WRITER is set by the derive workflow")
    def test_a_page_that_rederives_is_written_with_the_artifact(self):
        problems = conformance.persist(self.artifact, self.page, self.artifact_path, CORPUS,
                                       conformance.load_floor())
        self.assertIsNone(problems)
        with open(self.artifact_path) as f:
            self.assertEqual(json.load(f)["subject"], self.artifact["subject"])


class VerdictTest(unittest.TestCase):
    """A refusal is a result, and nothing else is a pass."""

    def verdict(self, kind, rustc, busty, code="BUSTY002", stdout="x\n", exit_code=0, rustc_code=None,
                phrase=None):
        return conformance.classify(kind, code, stdout, exit_code, rustc, busty, rustc_code, phrase)

    def test_a_refusal_is_never_a_pass(self):
        verdict, extra = self.verdict("pass", ran("x\n"), refused("BUSTY002"))
        self.assertEqual(verdict, "refused")
        self.assertFalse(extra.get("promote"), "a refusal was offered as a pass")

    def test_a_pass_case_refused_with_another_code_is_a_compiler_defect(self):
        """`BUSTY001` is an internal invariant; a result it is not."""
        verdict, extra = self.verdict("pass", ran("x\n"), refused("BUSTY001"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "wrong-code")

    def test_a_coded_refusal_outside_the_two_shapes_is_no_code(self):
        verdict, extra = self.verdict("pass", ran("x\n"), refused("WAT123"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "no-code")

    def test_a_pass_requires_the_same_stdout_byte_for_byte(self):
        verdict, extra = self.verdict("pass", ran("x\n"), ran("x"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "mismatch")

    def test_a_pass_requires_the_same_exit_code(self):
        verdict, extra = self.verdict("pass", ran("x\n", 0), ran("x\n", 1))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "mismatch")

    def test_a_coded_refusal_of_the_declared_case_is_refused(self):
        verdict, _ = self.verdict("refuse", ran("x\n"), refused("BUSTY002"))
        self.assertEqual(verdict, "refused")

    def test_a_refuse_row_that_pins_a_sentence_is_refused_by_a_message_that_carries_it(self):
        verdict, extra = self.verdict(
            "refuse", ran("x\n"),
            refused("BUSTY002", "a width or precision on a `char` is not implemented in this build"),
            phrase="a width or precision on a `char`")
        self.assertEqual(verdict, "refused")
        self.assertIn("on a `char`", extra["message"], "the sentence that answered the case is recorded")

    def test_a_refuse_row_whose_sentence_moved_fails_rather_than_reading_as_coverage(self):
        """The code says a surface is unimplemented; the phrase says which construct."""
        verdict, extra = self.verdict(
            "refuse", ran("x\n"),
            refused("BUSTY002", "a width or precision is not implemented in this build"),
            phrase="a width or precision on a `char`")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "wrong-phrase")
        self.assertIn("does not carry", extra["detail"])
        self.assertIn("is not implemented in this build", extra["message"],
                      "the sentence that did answer the case is in the record")

    def test_a_refusal_with_the_wrong_code_fails(self):
        verdict, extra = self.verdict("refuse", ran("x\n"), refused("BUSTY001"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "wrong-code")

    def test_a_refusal_with_no_code_fails(self):
        verdict, extra = self.verdict("pass", ran("x\n"), failed_with("nocode"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "nocode")

    def test_an_uncoded_failure_is_not_a_refusal(self):
        """A build that stops without a code is one a build system cannot read."""
        verdict, extra = self.verdict("pass", ran("x\n"), failed_with("nocode", "panicked"))
        self.assertEqual(verdict, "failed")

    def test_a_refuse_case_the_compiler_outgrew_is_a_promotion_not_a_pass(self):
        verdict, extra = self.verdict("refuse", ran("x\n"), ran("x\n"))
        self.assertEqual(verdict, "passed")
        self.assertTrue(extra.get("promote"), "the corpus must be told to promote a stale refusal")

    def test_a_refuse_case_the_compiler_compiles_wrongly_fails(self):
        verdict, extra = self.verdict("refuse", ran("x\n"), ran("y\n"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "mismatch")

    def test_a_reference_that_could_not_run_is_not_the_corpus_and_not_busty(self):
        """A broken host is nobody's defect; blaming the case is how `--write` rebases onto it."""
        for status in ("timeout", "unavailable", "unrunnable"):
            verdict, extra = self.verdict("pass", failed_with(status, "no cargo"), refused("BUSTY002"))
            self.assertEqual(verdict, "failed")
            self.assertEqual(extra["reason"], status)

    def test_a_case_rustc_rejects_is_the_corpus_failing_not_busty(self):
        verdict, extra = self.verdict("pass", refused("E0601"), refused("BUSTY002"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "corpus-invalid")

    def test_a_case_whose_recorded_stdout_is_wrong_is_corpus_invalid(self):
        verdict, extra = self.verdict("pass", ran("y\n"), ran("x\n"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "corpus-invalid")

    def test_a_case_whose_recorded_exit_is_wrong_is_corpus_invalid(self):
        """The stdout half is tested above; the exit half is the other way the header can be stale."""
        verdict, extra = self.verdict("pass", ran("x\n", 0), ran("x\n"), exit_code=3)
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "corpus-invalid")

    def test_a_program_printing_non_utf8_names_the_bytes(self):
        """The format cannot declare raw bytes; saying so beats blaming the case."""
        raw = {"status": "ran", "code": None, "stdout": "\\xff", "stdout_bytes": b"\xff",
               "stdout_sha256": hashlib.sha256(b"\xff").hexdigest(), "exit": 0, "detail": ""}
        verdict, extra = self.verdict("pass", raw, ran("x\n"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "corpus-invalid")
        self.assertIn("not valid UTF-8", extra["detail"])

    def test_an_error_case_with_no_reference_run_is_not_corpus_invalid(self):
        verdict, extra = self.verdict("error", failed_with("timeout", "180 s"), refused("E0601"), code="E0601")
        self.assertEqual(extra["reason"], "timeout")
        self.assertNotIn("rejected with None", extra["detail"])

    def test_an_error_case_rustc_compiles_is_corpus_invalid(self):
        """The detail names the case's own fault, not a code mismatch it does not have."""
        verdict, extra = self.verdict("error", ran("x\n"), refused("E0601"), code="E0601")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "corpus-invalid")
        self.assertIn("declares invalid", extra["detail"])

    def test_an_error_case_agrees_with_rustc_when_the_codes_match(self):
        verdict, _ = self.verdict("error", refused("E0601"), refused("E0601"), code="E0601")
        self.assertEqual(verdict, "passed")

    def test_an_error_case_with_a_different_code_fails(self):
        verdict, extra = self.verdict("error", refused("E0277"), refused("E0580"), code="E0277")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "wrong-code")

    def test_an_error_case_that_records_two_codes_is_a_divergence_not_a_pass(self):
        """Both compilers refuse the program; the codes still differ, and that is a finding."""
        verdict, extra = self.verdict("error", refused("E0277"), refused("E0580"),
                                      code="E0580", rustc_code="E0277")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "code-divergence")
        self.assertIn("E0277", extra["detail"])
        self.assertIn("E0580", extra["detail"])

    def test_an_error_case_that_busty_accepts_fails(self):
        verdict, extra = self.verdict("error", refused("E0601"), ran(""), code="E0601")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "silent-accept")

    def test_an_error_case_declaring_no_rustc_code_passes_when_rustc_emits_none(self):
        """`include_str!` of a file that is not UTF-8 is refused by rustc with no
        `E0xxx`, and a case has to be able to declare that reference."""
        verdict, _ = self.verdict("error", failed_with("nocode", "`bad.txt` wasn't a utf-8 file"),
                                  refused("BUSTY002"), code="BUSTY002", rustc_code="none")
        self.assertEqual(verdict, "passed")

    def test_an_error_case_declaring_no_rustc_code_needs_rustc_to_emit_no_code(self):
        verdict, extra = self.verdict("error", refused("E0601"), refused("BUSTY002"),
                                      code="BUSTY002", rustc_code="none")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "corpus-invalid")
        self.assertIn("carries no code", extra["detail"])
        self.assertIn("E0601", extra["detail"])

    def test_an_error_case_declaring_no_rustc_code_still_needs_bustys_code(self):
        verdict, extra = self.verdict("error", failed_with("nocode", "wasn't a utf-8 file"),
                                      refused("BUSTY001"), code="BUSTY002", rustc_code="none")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "wrong-code")
        verdict, extra = self.verdict("error", failed_with("nocode", "wasn't a utf-8 file"),
                                      ran("7\n"), code="BUSTY002", rustc_code="none")
        self.assertEqual(extra["reason"], "silent-accept")


class FloorTest(unittest.TestCase):
    def floor(self, min_cases=31, min_passed=10, exempt=()):
        entries = [entry if isinstance(entry, dict)
                   else {"case": entry, "reason": "mismatch", "why": "test"} for entry in exempt]
        return {"min_cases": min_cases, "min_passed": min_passed, "failed_exempt": entries}

    def totals(self, cases=31, passed=10, refused=20, failed=1):
        return {"cases": cases, "passed": passed, "refused": refused, "failed": failed}

    def failed(self, case, reason="mismatch"):
        return {"case": case, "verdict": "failed", "reason": reason}

    def test_a_shrunk_corpus_fails_the_floor(self):
        gate = conformance.gate_of(self.floor(), self.totals(cases=30), [self.failed("c")])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("shrank" in reason for reason in gate["reasons"]))

    def test_a_regressed_pass_count_fails_the_floor(self):
        gate = conformance.gate_of(self.floor(), self.totals(passed=9, refused=21), [self.failed("c")])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("the floor is 10" in reason for reason in gate["reasons"]))

    def test_a_new_failure_fails_the_floor(self):
        gate = conformance.gate_of(self.floor(exempt=["a"]), self.totals(failed=2),
                                   [self.failed("a"), self.failed("b")])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("b fails" in reason for reason in gate["reasons"]))

    def test_an_exempt_failure_is_met(self):
        gate = conformance.gate_of(self.floor(exempt=["a"]), self.totals(), [self.failed("a")])
        self.assertTrue(gate["ok"], gate["reasons"])

    def test_a_stale_exemption_fails_the_floor(self):
        """An exemption that outlives its bug is a hole in the gate."""
        gate = conformance.gate_of(self.floor(exempt=["a"]), self.totals(passed=11, refused=20, failed=0), [])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("stale" in reason for reason in gate["reasons"]))

    def refused_floor(self, entries):
        floor = self.floor()
        floor["refused_exempt"] = entries
        return floor

    def refused_pass(self, case, code="BUSTY002", message="a float argument is not implemented"):
        return {"case": case, "kind": "pass", "verdict": "refused", "refusal": code,
                "refusal_message": message}

    def test_a_pass_case_this_build_refuses_fails_the_floor(self):
        """A `pass` case that lands in the refused tally can never fail, so the gate names it."""
        gate = conformance.gate_of(self.floor(), self.totals(), [self.refused_pass("c")])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("can never fail" in reason for reason in gate["reasons"]))

    def test_a_refused_case_exempted_with_its_code_and_phrase_is_met(self):
        gate = conformance.gate_of(self.refused_floor([{"case": "c", "code": "BUSTY002",
                                                        "phrase": "a float argument", "reason": "floats"}]),
                                   self.totals(), [self.refused_pass("c")])
        self.assertTrue(gate["ok"], gate["reasons"])

    def test_a_refusal_exemption_with_another_code_fails_the_floor(self):
        gate = conformance.gate_of(self.refused_floor([{"case": "c", "code": "BUSTY004",
                                                        "phrase": "a float argument", "reason": "floats"}]),
                                   self.totals(), [self.refused_pass("c")])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("different defect" in reason for reason in gate["reasons"]))

    def test_a_refusal_exemption_whose_phrase_is_not_in_the_message_fails_the_floor(self):
        gate = conformance.gate_of(self.refused_floor([{"case": "c", "code": "BUSTY002",
                                                        "phrase": "a closure call", "reason": "floats"}]),
                                   self.totals(), [self.refused_pass("c")])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("something other than the surface" in reason for reason in gate["reasons"]))

    def test_a_stale_refusal_exemption_fails_the_floor(self):
        gate = conformance.gate_of(self.refused_floor([{"case": "c", "code": "BUSTY002",
                                                        "phrase": "a float argument", "reason": "floats"}]),
                                   self.totals(passed=11, refused=20, failed=0), [])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("stale" in reason for reason in gate["reasons"]))

    def refusal_exemption(self, case, code="BUSTY002", phrase="a float argument"):
        return {"case": case, "code": code, "phrase": phrase, "reason": "floats"}

    def test_the_writer_retires_a_refusal_exemption_it_measured_dead(self):
        """`gate_of` asks for the removal; only the writer may make it, so the write does.

        Asked of the gate alone this is a loop: the landing that makes an exempted case
        pass reddens the write that would raise `min_passed` over it, and every later
        writer run refuses the same entry (derive run 49845400007).
        """
        floor = self.refused_floor([self.refusal_exemption("c")])
        passed = [{"case": "c", "kind": "pass", "verdict": "passed"}]
        retired_floor, retired = conformance.retire_dead_exemptions(floor, passed)
        self.assertEqual(retired, ["refused_exempt: c"])
        self.assertEqual(retired_floor["refused_exempt"], [])
        gate = conformance.gate_of(retired_floor, self.totals(passed=11, refused=20, failed=0), passed)
        self.assertTrue(gate["ok"], gate["reasons"])

    def test_a_failed_exemption_the_run_no_longer_fails_is_retired(self):
        floor = self.floor(exempt=["a"])
        retired_floor, retired = conformance.retire_dead_exemptions(floor, [{"case": "a", "verdict": "passed"}])
        self.assertEqual(retired, ["failed_exempt: a"])
        self.assertEqual(retired_floor["failed_exempt"], [])

    def test_an_exemption_whose_case_still_refuses_is_left_for_the_gate(self):
        """A different refusal of the same case is a different defect, not a dead entry."""
        floor = self.refused_floor([self.refusal_exemption("c")])
        rows = [{"case": "c", "kind": "pass", "verdict": "refused", "refusal": "BUSTY004",
                 "refusal_message": "a closure call is not implemented in this build"}]
        retired_floor, retired = conformance.retire_dead_exemptions(floor, rows)
        self.assertEqual(retired, [])
        self.assertEqual(retired_floor["refused_exempt"], floor["refused_exempt"])
        self.assertFalse(conformance.gate_of(retired_floor, self.totals(), rows)["ok"])

    def test_an_exemption_for_a_case_the_run_did_not_measure_is_left_alone(self):
        """An absent case is a corpus decision for a person, not something a run retired."""
        floor = self.refused_floor([self.refusal_exemption("gone")])
        retired_floor, retired = conformance.retire_dead_exemptions(
            floor, [{"case": "other", "kind": "pass", "verdict": "passed"}])
        self.assertEqual(retired, [])
        self.assertTrue(retired_floor["refused_exempt"])

    def test_a_refusal_exemption_without_a_phrase_is_refused(self):
        """Without a phrase the exemption covers every `BUSTY002` of that case."""
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump({"min_cases": 31, "min_passed": 10,
                       "refused_exempt": [{"case": "c", "code": "BUSTY002", "reason": "floats"}]}, f)
            path = f.name
        try:
            with self.assertRaises(conformance.NoSubject) as caught:
                conformance.load_floor(path)
            self.assertIn("phrase", str(caught.exception))
        finally:
            os.unlink(path)

    def test_an_exemption_with_no_reason_is_refused(self):
        """Without a reason an exemption covers every failure of the file, a miscompile included."""
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump({"min_cases": 31, "min_passed": 10,
                       "failed_exempt": [{"case": "a", "why": "test"}]}, f)
            path = f.name
        try:
            with self.assertRaises(conformance.NoSubject):
                conformance.load_floor(path)
        finally:
            os.unlink(path)

    def test_an_exemption_that_states_no_reason_in_gate_of_fails(self):
        floor = {"min_cases": 1, "min_passed": 0,
                 "failed_exempt": [{"case": "a", "why": "test"}]}
        gate = conformance.gate_of(floor, self.totals(passed=0, refused=31, failed=31), [self.failed("a")])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("no reason" in reason for reason in gate["reasons"]), gate["reasons"])

    def test_a_floor_without_a_rung_is_not_a_floor(self):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump({"min_cases": 31, "failed_exempt": []}, f)
            path = f.name
        try:
            with self.assertRaises(conformance.NoSubject):
                conformance.load_floor(path)
        finally:
            os.unlink(path)

    def test_an_unstated_rung_fails_the_floor_rather_than_passing(self):
        gate = conformance.gate_of({"failed_exempt": []}, self.totals())
        self.assertFalse(gate["ok"])
        self.assertTrue(any("min_passed" in reason for reason in gate["reasons"]))

    def test_an_exemption_covers_its_reason_and_not_the_case(self):
        """A miscompile of the exempted file is not what the exemption was written for."""
        floor = self.floor(exempt=[{"case": "a", "reason": "code-divergence", "why": "test"}])
        gate = conformance.gate_of(floor, self.totals(), [self.failed("a", "mismatch")])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("covers only" in reason for reason in gate["reasons"]))

    def test_a_floor_json_that_is_not_an_object_is_refused(self):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            f.write('"x"')
            path = f.name
        try:
            with self.assertRaises(conformance.NoSubject):
                conformance.load_floor(path)
        finally:
            os.unlink(path)

    def test_a_rung_of_zero_is_refused(self):
        """A rung of zero requires nothing, and a corpus of refusals would meet it."""
        for rung in ({"min_cases": 31, "min_passed": 0}, {"min_cases": 0, "min_passed": 0}):
            with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
                json.dump(rung, f)
                path = f.name
            try:
                with self.assertRaises(conformance.NoSubject) as caught:
                    conformance.load_floor(path)
            finally:
                os.unlink(path)
            self.assertIn("requires nothing", str(caught.exception))

    def test_a_pass_rung_above_the_case_rung_is_refused(self):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump({"min_cases": 10, "min_passed": 11}, f)
            path = f.name
        try:
            with self.assertRaises(conformance.NoSubject) as caught:
                conformance.load_floor(path)
        finally:
            os.unlink(path)
        self.assertIn("above `min_cases`", str(caught.exception))

    def test_a_boolean_is_not_a_rung(self):
        for rung in ({"min_cases": True, "min_passed": 1}, {"min_cases": 1, "min_passed": False}):
            with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
                json.dump(rung, f)
                path = f.name
            try:
                with self.assertRaises(conformance.NoSubject):
                    conformance.load_floor(path)
            finally:
                os.unlink(path)

    def test_a_corpus_bigger_than_the_rung_passes_and_states_its_slack(self):
        """A minimum is what lets a branch add a case without editing the floor.

        Two branches that each grow the corpus used to write the same rung of
        `conformance/floor.json` and conflict by construction. The slack the minimum
        allows is not silent: the gate publishes it, and the writer is held to none.
        """
        gate = conformance.gate_of(self.floor(exempt=["c"]), self.totals(cases=32, passed=11), [self.failed("c")])
        self.assertTrue(gate["ok"], gate["reasons"])
        self.assertEqual(gate["slack"], {"cases": 1, "passed": 1})

    def test_the_writer_may_not_leave_slack(self):
        """The one mode that still demands an exact count, and the only one that can make it true."""
        gate = conformance.gate_of(self.floor(exempt=["c"]), self.totals(cases=32, passed=11), [self.failed("c")],
                                   tight=True)
        self.assertFalse(gate["ok"])
        self.assertTrue(any("raises `min_cases` to 32" in reason for reason in gate["reasons"]), gate["reasons"])
        self.assertTrue(any("raises `min_passed` to 11" in reason for reason in gate["reasons"]), gate["reasons"])

    def test_a_floor_at_the_count_passes_and_the_writer_is_tight(self):
        gate = conformance.gate_of(self.floor(), self.totals(cases=31, passed=11, refused=19, failed=0), [])
        self.assertTrue(gate["ok"], gate["reasons"])
        self.assertTrue(conformance.gate_of(self.floor(min_passed=11),
                                            self.totals(passed=11, refused=20, failed=0), [], tight=True)["ok"])

    def test_a_promoted_case_fails_the_floor_until_it_is_promoted(self):
        """A refusal the compiler outgrew has to become a pass and raise the floor."""
        rows = [{"case": "a", "verdict": "passed", "promote": True}]
        gate = conformance.gate_of(self.floor(min_passed=0), self.totals(passed=11), rows)
        self.assertFalse(gate["ok"])
        self.assertTrue(any("promoted" in reason for reason in gate["reasons"]))

    def test_the_committed_floor_exempts_only_what_it_names(self):
        with open(os.path.join(ROOT, "conformance", "floor.json")) as f:
            floor = json.load(f)
        named = [entry["case"] for entry in floor["failed_exempt"]]
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        failing = conformance.failing_cases(artifact)
        self.assertEqual(sorted(named), sorted(row["case"] for row in failing),
                         "the floor and the scoreboard disagree about which cases fail")
        for row, entry in zip(failing, floor["failed_exempt"]):
            self.assertEqual(row.get("reason"), entry.get("reason"),
                             "the floor exempts a different reason than the row fails for")


class ShardTest(unittest.TestCase):
    """A shard is a work split; the floor is the union's.

    The corpus is measured by N processes when a single one is the long pole of the
    merge bar, so two things have to be true of the split and one of the merge. The
    split has to be a partition — every case in exactly one shard, the same one in
    every process — and it has to be a *work* split: a shard reads no rung, because
    a third of a corpus against a minimum the whole corpus set is a number about
    nothing. The union is where the corpus becomes whole and where the floors, the
    exemptions and the per-case rows are decided.
    """

    def split(self, count):
        cases, _ = conformance.load_corpus(CORPUS)
        holdings = [conformance.shard_of(cases, index, count) for index in range(count)]
        return cases, holdings

    def test_every_case_lands_in_exactly_one_shard(self):
        cases, holdings = self.split(3)
        seen = {}
        for index, (held, _) in enumerate(holdings):
            for case in held:
                self.assertNotIn(case["path"], seen,
                                 "%s is in shard %s and shard %d" % (case["path"], seen.get(case["path"]), index))
                seen[case["path"]] = index
        self.assertEqual(sorted(seen), sorted(case["path"] for case in cases),
                         "a case in no shard is a case nobody measures")

    def test_a_shard_holds_whole_categories(self):
        cases, holdings = self.split(3)
        by_category = {}
        for held, categories in holdings:
            self.assertEqual(sorted({case["category"] for case in held}), categories)
            for case in held:
                by_category.setdefault(case["category"], set()).add(id(held))
        for category, holdings_seen in by_category.items():
            self.assertEqual(len(holdings_seen), 1, "%s is measured by two shards" % category)

    def test_the_split_is_the_same_in_every_process(self):
        first = [held for held, _ in self.split(3)[1]]
        second = [held for held, _ in self.split(3)[1]]
        self.assertEqual([[case["path"] for case in held] for held in first],
                         [[case["path"] for case in held] for held in second],
                         "two processes split the same corpus differently, so a union would see a gap and a "
                         "duplicate and could not tell either from a real one")

    def test_the_shards_of_a_split_carry_similar_work(self):
        _, holdings = self.split(3)
        sizes = [len(held) for held, _ in holdings]
        self.assertLessEqual(max(sizes) - min(sizes), 60,
                             "the split starves a shard: %s cases against %s" % (sizes, sizes))

    def shard_corpus(self, work):
        """A corpus of two categories, each one real case, for the union's refusals."""
        corpus = os.path.join(work, "corpus")
        for category in ("path", "str"):
            source = os.path.join(CORPUS, category)
            name = sorted(entry for entry in os.listdir(source) if entry.endswith(".rs"))[0]
            os.makedirs(os.path.join(corpus, category))
            shutil.copy(os.path.join(source, name), os.path.join(corpus, category, name))
        cases, digest = conformance.load_corpus(corpus)
        return corpus, cases, digest

    def binary(self, md5="aaaa", stale=False):
        return {"path": "compiler/target/debug/bustc", "md5": md5, "written": "2026-12-13T00:00:00Z",
                "newest_source": "2026-12-13T00:00:00Z", "stale": stale}

    def record(self, path, cases, index, count, bustc="aaaa", categories=None, binary=None):
        rows = [{"case": case["path"], "category": case["category"], "kind": case["kind"],
                 "verdict": "passed"} for case in cases]
        record = {
            "tool": "scripts/conformance.py",
            "interface": "cargo build with RUSTC naming bustc, then run both binaries",
            "subject": {"corpus": self.corpus, "cases": len(rows), "sha256": self.digest},
            "compilers": {"rustc": "rustc 1.99.0", "cargo": "cargo 1.99.0", "bustc": "bustc 0.1",
                          "bustc_sha256": bustc},
            "binary": binary if binary is not None else self.binary(md5=bustc),
            "host": "test", "measured_at": "2026-12-13T00:00:00Z", "run_s": 1.0,
            "totals": conformance.derive_totals(rows), "categories": conformance.derive_categories(rows),
            "cases": rows, "notes": conformance.NOTES,
            "shard": {"index": index, "count": count, "cases": len(rows),
                      "categories": categories if categories is not None
                      else sorted({row["category"] for row in rows})},
        }
        with open(path, "w", encoding="utf-8") as f:
            json.dump(record, f)
        return path

    def setUp(self):
        self.work = tempfile.mkdtemp(prefix="shards-")
        self.addCleanup(shutil.rmtree, self.work, ignore_errors=True)
        self.corpus, self.cases, self.digest = self.shard_corpus(self.work)

    def union(self, paths):
        return conformance.union_of(paths, self.corpus)

    def test_a_union_of_shards_is_the_corpus(self):
        records = [self.record(os.path.join(self.work, "0.json"), [case for case in self.cases
                                                                  if case["category"] == "path"], 0, 2),
                   self.record(os.path.join(self.work, "1.json"), [case for case in self.cases
                                                                  if case["category"] == "str"], 1, 2)]
        merged = self.union(records)
        self.assertEqual(merged["subject"]["cases"], len(self.cases))
        self.assertEqual(merged["totals"]["cases"], len(self.cases))
        self.assertEqual(sorted(row["case"] for row in merged["cases"]),
                         sorted(case["path"] for case in self.cases))
        self.assertEqual([block["index"] for block in merged["shards"]], [0, 1],
                         "the union does not say which shard measured what")

    def test_a_union_that_lost_a_case_is_refused(self):
        lost = [case for case in self.cases if case["category"] == "path"]
        records = [self.record(os.path.join(self.work, "0.json"), lost, 0, 2),
                   self.record(os.path.join(self.work, "1.json"), [], 1, 2, categories=["str"])]
        with self.assertRaises(conformance.NoSubject) as refused:
            self.union(records)
        self.assertIn("in no shard", str(refused.exception))
        self.assertIn("cannot be counted as passed", str(refused.exception))

    def test_a_case_measured_twice_is_refused(self):
        both = [case for case in self.cases]
        records = [self.record(os.path.join(self.work, "0.json"), both, 0, 2),
                   self.record(os.path.join(self.work, "1.json"), both, 1, 2)]
        with self.assertRaises(conformance.NoSubject) as refused:
            self.union(records)
        self.assertIn("measured by two shards", str(refused.exception))

    def test_a_missing_shard_is_refused(self):
        records = [self.record(os.path.join(self.work, "0.json"),
                               [case for case in self.cases if case["category"] == "path"], 0, 3)]
        with self.assertRaises(conformance.NoSubject) as refused:
            self.union(records)
        self.assertIn("every shard must report", str(refused.exception))

    def test_shards_that_measured_different_compilers_are_refused(self):
        records = [self.record(os.path.join(self.work, "0.json"),
                               [case for case in self.cases if case["category"] == "path"], 0, 2,
                               bustc="aaaa"),
                   self.record(os.path.join(self.work, "1.json"),
                               [case for case in self.cases if case["category"] == "str"], 1, 2,
                               bustc="bbbb")]
        with self.assertRaises(conformance.NoSubject) as refused:
            self.union(records)
        self.assertIn("different compilers", str(refused.exception))

    def test_shards_that_staged_one_binary_apart_are_one_run(self):
        """Three machines, one binary, three landing times: the union is still one run.

        `written` is when the copy arrived on that host and `newest_source` is what
        was newest in its checkout; both are provenance and both differ by seconds
        between machines that measured identical bytes (`md5`, and `bustc_sha256` in
        the `compilers` block). A union that compared the whole block refused a
        sharded run of a single build for the order its copies were made.
        """
        records = [self.record(os.path.join(self.work, "0.json"),
                               [case for case in self.cases if case["category"] == "path"], 0, 2),
                   self.record(os.path.join(self.work, "1.json"),
                               [case for case in self.cases if case["category"] == "str"], 1, 2,
                               binary=dict(self.binary(md5="aaaa"), written="2026-12-13T00:01:09Z",
                                           newest_source="2026-12-13T00:00:12Z"))]
        merged = self.union(records)
        self.assertEqual(merged["totals"]["cases"], len(self.cases))
        self.assertEqual([block["binary"]["md5"] for block in merged["shards"]], ["aaaa", "aaaa"],
                         "the union does not carry the binary each shard measured")

    def test_shards_that_measured_different_binaries_are_refused(self):
        records = [self.record(os.path.join(self.work, "0.json"),
                               [case for case in self.cases if case["category"] == "path"], 0, 2,
                               bustc="aaaa"),
                   self.record(os.path.join(self.work, "1.json"),
                               [case for case in self.cases if case["category"] == "str"], 1, 2,
                               binary=self.binary(md5="bbbb"))]
        with self.assertRaises(conformance.NoSubject) as refused:
            self.union(records)
        self.assertIn("measured by different binaries", str(refused.exception))

    def test_records_from_different_splits_are_refused(self):
        records = [self.record(os.path.join(self.work, "0.json"),
                               [case for case in self.cases if case["category"] == "path"], 0, 2),
                   self.record(os.path.join(self.work, "1.json"),
                               [case for case in self.cases if case["category"] == "str"], 1, 3)]
        with self.assertRaises(conformance.NoSubject) as refused:
            self.union(records)
        self.assertIn("different splits", str(refused.exception))

    def test_a_whole_run_is_not_a_shard_record(self):
        path = self.record(os.path.join(self.work, "0.json"), self.cases, 0, 1)
        with open(path) as f:
            record = json.load(f)
        del record["shard"]
        with open(path, "w") as f:
            json.dump(record, f)
        with self.assertRaises(conformance.NoSubject) as refused:
            self.union([path])
        self.assertIn("carries no `shard` block", str(refused.exception))

    def test_a_shard_reads_no_floor_and_loses_no_case_outside_its_slice(self):
        """`--gate --shard` holds rows, not rungs: the three flags that say so."""
        cases, _ = conformance.load_corpus(CORPUS)
        held, _ = conformance.shard_of(cases, 0, 3)
        artifact = {"cases": [{"case": case["path"], "verdict": "passed"} for case in held]}
        reference = {"cases": [{"case": case["path"], "verdict": "passed"} for case in cases]}
        floor = {"min_cases": len(cases), "min_passed": len(cases)}
        problems = conformance.regressions(artifact, reference, floor, totals=False, missing=False)
        self.assertEqual(problems, [], "a shard was held to the union's cases and the union's rungs")


class MergeFlagTest(unittest.TestCase):
    """`--run --merge` makes a split whole without deciding it against a floor.

    The LLVM backend's two arms are a split whose verdict is
    `scripts/llvm_arm_verdicts.py`'s and not `conformance/floor.json`'s: the floor
    is a claim about the native backend's corpus, and an arm's record is a set of
    rows another script reads. So the merge has to be the same honest union — a
    case in no shard, a case in two, records of different splits or compilers are
    refusals — and it has to read no rung and no `origin/master`, because there is
    no floor here to read.
    """

    def setUp(self):
        self.work = tempfile.mkdtemp(prefix="merge-")
        self.addCleanup(shutil.rmtree, self.work, ignore_errors=True)
        # The union's own refusals are ShardTest's, so the records come from there
        # rather than from a second copy of the same fixture.
        helper = ShardTest("test_a_union_of_shards_is_the_corpus")
        self.corpus, self.cases, digest = helper.shard_corpus(self.work)
        helper.corpus, helper.digest = self.corpus, digest
        self.helper = helper

    def records(self, drop=None):
        """The two shard records of this fixture, optionally one row short."""
        held = {category: [case for case in self.cases if case["category"] == category]
                for category in ("path", "str")}
        if drop is not None:
            held[drop["category"]] = [case for case in held[drop["category"]] if case["path"] != drop["path"]]
        return [self.helper.record(os.path.join(self.work, "0.json"), held["path"], 0, 2),
                self.helper.record(os.path.join(self.work, "1.json"), held["str"], 1, 2)]

    def run_merge(self, argv):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = conformance.main(argv)
        return code, out.getvalue()

    def test_a_merge_is_the_whole_record_and_reads_no_floor(self):
        # No `--floor` and no `origin/master`: the merge decides nothing, so the
        # record it prints must not depend on either.
        code, text = self.run_merge(["--run", "--merge"] + self.records() + ["--corpus", self.corpus])
        self.assertEqual(code, 0, text)
        merged = json.loads(text)
        self.assertNotIn("gate", merged, "a merge that carried a gate block would be a verdict it did not make")
        self.assertEqual(sorted(row["case"] for row in merged["cases"]),
                         sorted(case["path"] for case in self.cases))
        self.assertEqual([block["index"] for block in merged["shards"]], [0, 1],
                         "the merged record does not say which shard measured what")

    def test_a_merge_that_lost_a_case_is_refused(self):
        code, text = self.run_merge(["--run", "--merge"] + self.records(drop=self.cases[0])
                                    + ["--corpus", self.corpus])
        self.assertEqual(code, 2, "a case in no shard merged as if the corpus were whole")
        self.assertIn(self.cases[0]["path"], json.loads(text)["problems"][0])
        self.assertIn("in no shard", json.loads(text)["problems"][0])

    def test_a_merge_without_run_is_refused(self):
        code, text = self.run_merge(["--merge"] + self.records() + ["--corpus", self.corpus])
        self.assertEqual(code, 2)
        self.assertIn("it is a `--run`", json.loads(text)["problems"][0])
        self.assertIn("--gate --union", json.loads(text)["problems"][0],
                      "a reader sent from `--merge` to `--gate` is not sent to the union they want")

    def test_a_merge_cannot_also_be_a_shard_or_a_union(self):
        records = self.records()
        # The records come before the flag under test: `--merge` takes a list, and an
        # option in its place is argparse's refusal rather than this one's.
        code, text = self.run_merge(["--run", "--merge"] + records + ["--shard", "0/2",
                                                                      "--corpus", self.corpus])
        self.assertEqual(code, 2)
        self.assertIn("cannot also be a shard", json.loads(text)["problems"][0])
        code, text = self.run_merge(["--run", "--merge"] + records + ["--union"] + records
                                    + ["--corpus", self.corpus])
        self.assertEqual(code, 2)
        self.assertIn("`--merge` and `--union` both merge shard records", json.loads(text)["problems"][0])

    def test_a_run_union_points_at_merge(self):
        code, text = self.run_merge(["--run", "--union"] + self.records() + ["--corpus", self.corpus])
        self.assertEqual(code, 2)
        self.assertIn("that is `--merge`", json.loads(text)["problems"][0],
                      "`--run --union` is refused and the refusal does not name the flag that does this")

    def test_a_page_check_refuses_a_split(self):
        code, text = self.run_merge(["--check", "--merge"] + self.records() + ["--corpus", self.corpus])
        self.assertEqual(code, 2)
        self.assertIn("splits of a measured run", json.loads(text)["problems"][0])


if __name__ == "__main__":
    unittest.main()

class PromotionTest(unittest.TestCase):
    """The writer repairs a `refuse` row it found outgrown, instead of refusing the write.

    A `refuse` row the compiler has outgrown is debt: the corpus says the surface is
    missing and the run says it is there, byte for byte. `--write` used to exit 2 over it,
    which left the state only a person could clear -- three mornings running. The writer
    found the row, holds the observation, and is the only actor that raises `min_passed` in
    the same commit, so it promotes here.
    """

    CASE = (
        '// kind = "refuse"\n'
        '// code = "BUSTY002"\n'
        '// stdout = "old\\n"\n'
        '// exit = 0\n'
        '//\n'
        '// A prose sentence that survives the promotion.\n'
        '// ---\n'
        'fn main() { println!("x"); }\n'
    )

    def setUp(self):
        self.tree = tempfile.mkdtemp(prefix="promote-")
        self.path = os.path.join(self.tree, "conformance", "corpus", "crate", "c.rs")
        os.makedirs(os.path.dirname(self.path))
        with open(self.path, "w", encoding="utf-8") as f:
            f.write(self.CASE)
        self.row = {"case": "conformance/corpus/crate/c.rs", "category": "crate", "kind": "refuse",
                    "verdict": "passed", "promote": True,
                    "rustc": {"status": "ran", "stdout": "  x|x  | x |\n", "exit": 0}}
        self.artifact = {"cases": [dict(self.row)],
                         "totals": {"cases": 1, "passed": 1, "passed_promoted": 1,
                                    "passed_behaviour": 0, "passed_diagnostic": 0,
                                    "refused": 0, "failed": 0},
                         "categories": []}

    def tearDown(self):
        shutil.rmtree(self.tree, ignore_errors=True)

    def header(self):
        with open(self.path, encoding="utf-8") as f:
            return [line for line in f.read().splitlines() if line.startswith("// ") or line == "//"]

    def test_the_row_becomes_the_pass_row_it_now_is(self):
        promoted = conformance.promote_outgrown(self.artifact, root=self.tree)
        self.assertEqual(promoted, ["conformance/corpus/crate/c.rs"])
        header = self.header()
        self.assertIn('// kind = "pass"', header)
        self.assertNotIn('// code = "BUSTY002"', header, "a pass row kept the refusal's code")
        self.assertIn('// stdout = "  x|x  | x |\\n"', header,
                      "the promoted row does not carry what rustc printed")
        self.assertIn("// A prose sentence that survives the promotion.", header,
                      "the promotion rewrote the prose")
        with open(self.path, encoding="utf-8") as f:
            self.assertIn('fn main() { println!("x"); }', f.read(), "the promotion rewrote the source")

    def test_the_row_and_the_totals_agree_with_the_file(self):
        conformance.promote_outgrown(self.artifact, root=self.tree)
        row = self.artifact["cases"][0]
        self.assertEqual(row["kind"], "pass")
        self.assertNotIn("promote", row)
        self.assertEqual(self.artifact["totals"]["passed_promoted"], 0)
        self.assertEqual(self.artifact["totals"]["passed_behaviour"], 1)

    def test_the_record_is_the_writers_and_it_gets_the_row(self):
        """A branch flips the header; the record row is written here, on master, because a
        branch that appends to it conflicts with every other branch that does."""
        conformance.promote_outgrown(self.artifact, root=self.tree)
        record = os.path.join(self.tree, conformance.PROMOTIONS)
        with open(record, encoding="utf-8") as f:
            rows = [line for line in f.read().splitlines() if line.strip()]
        self.assertEqual(rows, ["conformance/corpus/crate/c.rs\tnow_passes"], rows)

    def test_a_second_run_does_not_write_the_row_twice(self):
        conformance.promote_outgrown(self.artifact, root=self.tree)
        again = {"cases": [dict(self.row, promote=True, kind="refuse")], "totals": {}, "categories": []}
        conformance.promote_outgrown(again, root=self.tree)
        with open(os.path.join(self.tree, conformance.PROMOTIONS), encoding="utf-8") as f:
            rows = [line for line in f.read().splitlines() if line.strip()]
        self.assertEqual(len(rows), 1, rows)

    def test_a_row_that_stopped_matching_rustc_is_left_to_a_person(self):
        self.artifact["cases"][0] = {"case": "conformance/corpus/crate/c.rs", "category": "crate",
                                     "kind": "refuse", "verdict": "failed", "reason": "mismatch",
                                     "rustc": {"status": "ran", "stdout": "other\\n", "exit": 0}}
        self.assertEqual(conformance.promote_outgrown(self.artifact, root=self.tree), [])
        self.assertIn('// kind = "refuse"', self.header(), "a failing row was promoted")

    def test_a_row_whose_rustc_arm_did_not_run_is_not_promoted(self):
        self.artifact["cases"][0]["rustc"] = {"status": "missing"}
        self.assertEqual(conformance.promote_outgrown(self.artifact, root=self.tree), [])
        self.assertIn('// kind = "refuse"', self.header())

    PASS_CASE = ('// kind = "pass"\n'
                 '// stdout = "y\\n"\n'
                 '// exit = 0\n'
                 '// ---\n'
                 'fn main() { println!("y"); }\n')

    def corpus_tree(self):
        """One `refuse` row and one `pass` row, as a corpus of their own."""
        corpus = os.path.join(self.tree, "corpus")
        os.makedirs(os.path.join(corpus, "crate"))
        for name, text in (("c.rs", self.CASE), ("d.rs", self.PASS_CASE)):
            with open(os.path.join(corpus, "crate", name), "w", encoding="utf-8") as f:
                f.write(text)
        return corpus

    def artifact_of(self, corpus, outgrown="c"):
        """Every case of `corpus` as `measure()` leaves it, with one row the compiler outgrew."""
        cases, digest = conformance.load_corpus(corpus)
        rows = []
        for case in cases:
            row = {"case": case["path"], "category": case["category"], "kind": case["kind"],
                   "verdict": "passed"}
            if case["name"] == outgrown:
                row.update(kind="refuse", promote=True,
                           rustc={"status": "ran", "stdout": "one\n", "exit": 0})
            rows.append(row)
        return {"subject": {"corpus": conformance.repo_path(corpus), "cases": len(cases),
                            "sha256": digest},
                "compilers": {"rustc": "r", "bustc": "b"}, "notes": conformance.NOTES,
                "totals": conformance.derive_totals(rows),
                "categories": conformance.derive_categories(rows), "cases": rows}

    def test_the_subject_follows_the_promotion_the_writer_made(self):
        """The corpus a write publishes is the one it leaves, not the one it read.

        A promotion rewrites a case file, so the digest `measure()` recorded no longer
        describes the tree on disk, and `persist()`'s freshness check refused the write
        over the digest the write itself had just changed — derive run 50038217178 read
        `the corpus on disk is sha256 2fcd8f3c and the artifact describes df4454be`, and
        the only act that repairs the record is the write that refused.
        """
        corpus = self.corpus_tree()
        artifact = self.artifact_of(corpus)
        measured = conformance.load_corpus(corpus)[1]
        promoted = conformance.promote_outgrown(artifact, root=self.tree, corpus=corpus)
        self.assertEqual(len(promoted), 1, promoted)
        self.assertEqual(artifact["subject"]["sha256"], conformance.load_corpus(corpus)[1])
        self.assertEqual(artifact["subject"]["cases"], 2)
        self.assertNotEqual(artifact["subject"]["sha256"], measured,
                            "the subject still describes the corpus this run measured")

    def test_a_case_this_run_did_not_promote_still_refuses_the_write(self):
        """A landing that moves the corpus under the measurement is not the writer's change.

        The promotion is attributed, not assumed: the only paths the write may leave
        different are the ones it promoted, or a run that measured one tree would
        publish a record of another.
        """
        corpus = self.corpus_tree()
        artifact = self.artifact_of(corpus)
        stray = os.path.join(corpus, "crate", "d.rs")
        real = conformance.rewrite_promoted_case

        def rewrite(path, stdout, exit_code):
            text = real(path, stdout, exit_code)
            with open(stray, "w", encoding="utf-8") as f:
                f.write(self.PASS_CASE.replace('"y\\n"', '"z\\n"'))
            return text

        conformance.rewrite_promoted_case = rewrite
        try:
            with self.assertRaises(conformance.CaseError) as caught:
                conformance.promote_outgrown(artifact, root=self.tree, corpus=corpus)
        finally:
            conformance.rewrite_promoted_case = real
        self.assertIn("changed under this write", str(caught.exception))
