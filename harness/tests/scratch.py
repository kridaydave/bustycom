"""Scratch a self-check owns: on the disk its lane gave it, and written whole.

A starved lane died on `cannot read /tmp/tmp…/cells-tier-1000000.json`, which names the
file and not the cause. Three causes look identical from that message, and all three are
a property of *where* the file lives and *how* it was written rather than of the number
under test:

* `/tmp` on many of these boxes is a tmpfs shared with every other job on the worker, so
  a suite that stages a 1M-line crate there is competing for a machine-wide quota with
  three conformance shards. `EDQUOT` arrives as a short write, and a short write read
  back is a decoder message.
* `open(path, "w")` truncates before it writes, so any reader that arrives between the
  two sees a file of the right name and the wrong bytes. A test that asserts a parse
  fails then reports a fixture it wrote itself.
* a directory `tempfile` owns disappears with its owner, and a *subsequent* read names a
  path no test any more writes (D-30 was that shape, one directory out).

So this module answers the three with the lane's own scratch root, a rename instead of a
truncate, and a read that says what was on disk. Nothing here is about a measurement:
the values under test are unchanged.
"""

import json
import os
import shutil
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# The checkout's own scratch. Gitignored, beside `runs/`, on the same filesystem as the
# tree, and never `/tmp`: a suite that runs on a box where no lane variable is set still
# stages onto the data disk the checkout was cloned to.
OURS = os.path.join(ROOT, ".selftest-scratch")


def root() -> str:
    """The directory a self-check should stage into, created if it is the checkout's own.

    `BUSTY_TMP_ROOT` is what the `selftest` lane exports on a self-hosted box: a scratch
    tree the job owns on the runner's data disk, beside the build tree and outside the
    3.8 GB tmpfs that `/tmp` is there. A box that sets nothing gets the checkout's own
    `.selftest-scratch`, which is the same promise made a different way.
    """
    given = os.environ.get("BUSTY_TMP_ROOT") or ""
    if given and os.path.isdir(given):
        return given
    os.makedirs(OURS, exist_ok=True)
    return OURS


def scratch(prefix: str = "busty-selftest-") -> tempfile.TemporaryDirectory:
    """A temporary directory on `root()`, removed when its `with` block ends."""
    return tempfile.TemporaryDirectory(prefix=prefix, dir=root())


def write_whole(path: str, text: str) -> None:
    """Write `path` whole or not at all.

    The rename is the point: `os.replace` is atomic within a filesystem, so a reader
    sees either the previous file or this one, and never the empty interval a truncating
    `open(path, "w")` opens. The temporary name carries the pid, so two suites staging
    into the same scratch directory cannot collide on it.
    """
    part = "%s.part-%d" % (path, os.getpid())
    try:
        with open(part, "w") as f:
            f.write(text)
        os.replace(part, path)
    except BaseException:
        # A write that could not finish is not a file: the previous artifact stays, and
        # the half one is removed rather than left for the next reader to parse.
        try:
            os.unlink(part)
        except OSError:
            pass
        raise


def write_json(path: str, data) -> None:
    """`write_whole` for a JSON artifact."""
    write_whole(path, json.dumps(data))


def copy_whole(src: str, dst: str) -> None:
    """Copy a file into place whole, so a reader never sees a half-written copy."""
    part = "%s.part-%d" % (dst, os.getpid())
    try:
        shutil.copyfile(src, part)
        os.replace(part, dst)
    except BaseException:
        try:
            os.unlink(part)
        except OSError:
            pass
        raise
