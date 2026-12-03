"""What a case leaves on disk.

Sizes are how a compile's output stops being invisible: an .rmeta, an .rlib and
a dep-graph.bin are real costs that a wall time does not show. Globs resolve
under the case's output directory; paths that match nothing contribute zero
bytes and a count of zero, which is data (the artifact was not produced).
"""

import glob
import os


def tree_bytes(path: str) -> int:
    """Bytes of the regular files under path, symlinks not followed."""
    total = 0
    for dirpath, dirnames, filenames in os.walk(path):
        dirnames[:] = [d for d in dirnames if not os.path.islink(os.path.join(dirpath, d))]
        for name in filenames:
            p = os.path.join(dirpath, name)
            try:
                if os.path.isfile(p) and not os.path.islink(p):
                    total += os.path.getsize(p)
            except OSError:
                pass
    return total


def glob_sizes(root: str, patterns) -> dict:
    """{pattern: {"bytes": n, "files": k}} for each glob, resolved under root."""
    out = {}
    for pattern in patterns or []:
        full = pattern if os.path.isabs(pattern) else os.path.join(root, pattern)
        files = [p for p in glob.glob(full, recursive=True) if os.path.isfile(p)]
        total = 0
        for p in files:
            try:
                total += os.path.getsize(p)
            except OSError:
                pass
        out[pattern] = {"bytes": total, "files": len(files)}
    return out


def incremental_stats(path: str) -> dict:
    """The cache a case keeps across reps: total bytes and the dep graph alone.

    rustc nests each session under <cache>/<crate>-<hash>/s-<hash>/dep-graph.bin,
    so the dep graph is found by walking, not at a fixed path."""
    dep_bytes = 0
    for dirpath, dirnames, filenames in os.walk(path):
        dirnames[:] = [d for d in dirnames if not os.path.islink(os.path.join(dirpath, d))]
        for name in filenames:
            if name != "dep-graph.bin":
                continue
            try:
                dep_bytes += os.path.getsize(os.path.join(dirpath, name))
            except OSError:
                pass
    return {"dir": path, "bytes": tree_bytes(path), "dep_graph_bytes": dep_bytes}
