"""Which binary a measurement was taken with, and whether the tree moved under it.

A build that printed `Finished` can hand back a binary older than the last edit: it
survives a tree it no longer matches, because `cargo` rebuilds only the crates whose
fingerprints changed and a verdict can be about a binary whose other crates are the ones
it inherited. So the two facts a number needs beside it are the binary's identity and
whether a source is newer than it.

One definition, because two spellings of one answer is how this build keeps getting
bitten: `scripts/conformance.py` carried this pair privately (`source_mtimes`,
`binary_identity`) and computed it only on the `--text` path, which is not how the lane
runs. `scripts/head_to_head.py` writes the same record into its artifact, and
`scripts/check_bar.py` refuses an artifact whose binary is older than the tree. The
corpus rig should call this module rather than keep its own copy.
"""

import hashlib
import os
import subprocess
import time

# Where a compiler's sources live. The manifests are in the list because a dependency
# bump changes what the binary is without touching a `.rs` file.
SOURCE_ROOTS = ("compiler/crates", "compiler/Cargo.toml", "compiler/Cargo.lock")

# What counts as a source under those roots. `.c` and `.h` are here because two of them
# are compiled into the binary -- `compiler/crates/busty-driver/src/hashmap_runtime.c` and
# `std_runtime.c` -- so a frozen binary built before a runtime edit matched every `.rs`
# stamp and still answered `stale: false`, which is exactly the false green this module
# exists to prevent. `build.rs` needs no entry: it ends in `.rs`.
SOURCE_SUFFIXES = (".rs", ".c", ".h")
SOURCE_NAMES = ("Cargo.toml",)


def source_paths(root):
    """Every file `source_mtimes` reads, as a path.

    The paths, not only the stamps, because a gate runner has to *freeze* the same set the
    check reads: a runner that spells its own pattern by hand (`-name '*.rs'`) freezes a
    narrower tree than the check it is protecting, which is how a runtime `.c` edit went
    unseen until it was widened here. `scripts/freeze_sources.py` walks this function.
    """
    for rel in SOURCE_ROOTS:
        full = os.path.join(root, rel)
        if os.path.isfile(full):
            yield full
            continue
        for base, dirs, files in os.walk(full):
            dirs[:] = [d for d in dirs if d != "target"]
            for name in files:
                if name.endswith(SOURCE_SUFFIXES) or name in SOURCE_NAMES:
                    yield os.path.join(base, name)


def source_mtimes(root):
    """Every `.rs`, `.c`, `.h` file and manifest under the compiler, with its mtime."""
    return [os.path.getmtime(path) for path in source_paths(root)]


def binary_identity(path, root):
    """The binary's path, md5, when it was written, and whether a source is newer.

    `stale` is the field a verdict has to read: a source newer than the binary means the
    build covered a tree this measurement is not about, which is a different compiler and
    therefore a different number. `written` and `newest_source` are printed so a reader
    can see how far apart they are instead of taking a boolean on trust.
    """
    try:
        with open(path, "rb") as f:
            digest = hashlib.md5(f.read()).hexdigest()
        written = os.path.getmtime(path)
    except OSError:
        return None
    stamps = source_mtimes(root)
    newest = max(stamps) if stamps else None
    return {
        # Relative to the tree when it is inside it, absolute when it is not: the same
        # spelling `scripts/conformance.py` already publishes, so this module is a
        # drop-in for its private copy rather than a second vocabulary.
        "path": (os.path.relpath(os.path.abspath(path), os.path.abspath(root))
                 if os.path.abspath(path).startswith(os.path.abspath(root) + os.sep)
                 else os.path.abspath(path)),
        "md5": digest,
        "written": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(written)),
        "newest_source": (time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(newest))
                          if newest is not None else None),
        "stale": newest is not None and newest > written,
    }


def head_record(root):
    """The commit the tree is at, and whether work has moved past it.

    A row names the binary it measured (`md5`) and, until this existed, nothing that
    names the tree: the 68 memory artifacts on the crew drive carried 0 git revisions
    between them, so the one row the record could cite was tied to its commit by the
    prose of the report beside it and by nothing inside the artifact. `head_dirty` is
    recorded because a sha over uncommitted work is a provenance claim that is not
    true -- a reader has to be able to see that the tree had moved past the commit.

    Not a git repository, or a git that cannot answer, gives `None`: an absent
    revision is a gap a caller can refuse, while a guessed one is a lie.
    """
    def _git(*args):
        try:
            done = subprocess.run(("git",) + args, cwd=root, timeout=30,
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        except (OSError, subprocess.SubprocessError):
            return None
        if done.returncode != 0:
            return None
        return done.stdout.decode("utf-8", "replace").strip()

    sha = _git("rev-parse", "HEAD")
    status = _git("status", "--porcelain")
    return {"head_sha": sha or None,
            "head_dirty": (bool(status) if status is not None else None)}
