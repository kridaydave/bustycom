import sys, collections
sys.path.insert(0, '.')
from core import exec as ex

def rep(shell, cmd, n=10):
    counts = collections.Counter()
    for _ in range(n):
        rec = ex.run([shell, "-c", cmd], monitor_tree=True)
        counts[tuple(rec.get("tree_child_names") or [])] += 1
    return counts

for shell in ("/bin/bash", "/usr/bin/dash"):
    for cmd in ("sleep 0.25", "sleep 0.25 | cat"):
        print(f"{shell:14} {cmd:20} -> {dict(rep(shell, cmd))}")
