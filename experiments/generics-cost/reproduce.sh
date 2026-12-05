#!/usr/bin/env bash
# Rebuild the crate, check the build against the record, then re-measure.
#
# The record in this directory is a toolchain-specific build: the reported code
# sizes are `size -A` on these five binaries, and the ARM rules require a
# fingerprint gate rather than a green exit. Every deterministic figure is
# checked before anything is timed, and a build that does not reproduce the
# recorded fingerprints exits 2 without writing a summary:
#
#   * the `.text` size of each of the five binaries;
#   * `nm`'s count of `full_mono` instantiations in `only-mono` (4);
#   * the number of indirect calls inside `collect::full_dyn` (14);
#   * zero vector instructions inside any `full_*`/`proc_*` pipeline function;
#   * the shape-B byte digests and the shape-A fold `sink` per kind.
#
# Then it re-measures the matrix (a few seconds), writes the fresh rows to
# `results/work/`, and checks the one wall-independent claim the record makes:
# peak RSS is the same across arms. The wall ratios are printed beside the
# record but not gated for equality — on a busy host (this one runs at load 5-8)
# the factor is a magnitude, and the record says so.
#
#   ./reproduce.sh                # fingerprints, then the whole matrix, 7 rounds
#   ROUNDS=21 ./reproduce.sh      # more rounds per stage
#   SKIP_MEASURE=1 ./reproduce.sh # fingerprints only
#
# Exit 0 reproduced, 2 a fingerprint mismatch (including a foreign toolchain),
# 3 the measurement produced no rows or an empty plan.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
WORK=${WORK:-$HERE/results/work}
ROUNDS=${ROUNDS:-7}
RUSTC_VERSION="1.96.1"
mkdir -p "$WORK"

echo "=== toolchain ==="
rustc -Vv
if ! rustc -V | grep -q " $RUSTC_VERSION "; then
  echo "the record's fingerprints are rustc $RUSTC_VERSION; this is" \
       "$(rustc -V) and its binaries have different .text sizes" >&2
  echo "nothing is measured against a fingerprint it cannot match" >&2
  exit 2
fi

echo "=== build ==="
(cd "$HERE" && cargo build --release --offline)

echo "=== the fingerprints, read off the build ==="
python3 - "$HERE" "$WORK/inspection.json" <<'PY'
import json, re, subprocess, sys

here, out = sys.argv[1], sys.argv[2]
target = f"{here}/target/release"
BINARIES = ("only-mono1", "only-mono", "only-mono16", "only-dyn", "only-dict")
VECTOR = re.compile(r"%xmm|%ymm|%zmm")
PIPELINE = re.compile(r"collect::(full|proc)_(mono|dyn|dict|noinline)")


def blocks(binary):
    text = subprocess.run(["objdump", "-d", "--demangle", f"{target}/{binary}"],
                          capture_output=True, text=True, check=True).stdout
    current, out = None, {}
    for line in text.splitlines():
        head = re.match(r"^([0-9a-f]+) <(.+)>:$", line.strip())
        if head:
            current = head.group(2)
            out[current] = []
        elif current is not None and re.match(r"^[0-9a-f]+:", line.strip()):
            out[current].append(line)
    return out


def text_bytes(binary):
    got = subprocess.run(["size", "-A", f"{target}/{binary}"],
                         capture_output=True, text=True, check=True).stdout
    for line in got.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[0] == ".text":
            return int(parts[1])
    raise SystemExit(f"no .text in size -A for {binary}")


def run(*args):
    got = subprocess.run([f"{target}/generics-cost", *args], capture_output=True,
                         text=True, check=True)
    return json.loads(got.stdout)


record = {
    "rustc": subprocess.run(["rustc", "-V"], capture_output=True, text=True).stdout.strip(),
    "llvm": next((l.split(":", 1)[1].strip() for l in
                  subprocess.run(["rustc", "-Vv"], capture_output=True, text=True).stdout.splitlines()
                  if l.startswith("LLVM version")), None),
    "governor": None,
    "noise": None,
    "text_bytes": {b: text_bytes(b) for b in BINARIES},
}

try:
    record["governor"] = open("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor").read().strip()
except OSError:
    pass
try:
    doctor = json.loads(subprocess.run(["bash", "-c", f"{sys.argv[1]}/../../busty doctor --json"],
                                       capture_output=True, text=True, check=True).stdout)
    record["noise"] = (doctor.get("noise") or {}).get("level")
except Exception:
    pass

symbols = subprocess.run(["nm", "--defined-only", f"{target}/only-mono"],
                         capture_output=True, text=True, check=True).stdout
record["full_mono_symbols"] = sum(1 for l in symbols.splitlines() if "full_mono" in l)
driver = subprocess.run(["nm", "--defined-only", f"{target}/generics-cost"],
                        capture_output=True, text=True, check=True).stdout
record["ni_mix_symbols"] = sum(1 for l in driver.splitlines() if "ni_mix" in l)

every = {binary: blocks(binary) for binary in BINARIES}
record["indirect_in_full_dyn"] = sum(
    1 for name, lines in every["only-dyn"].items() if name.endswith("collect::full_dyn")
    for l in lines if re.search(r"\bcallq?\s+\*", l))
# Both scans cover every binary, not just the dyn one: "no SIMD in the pipeline" is a
# claim about all five, and `only-mono1`/`only-mono16` hold 2,724 whole-binary vector
# instructions against `only-dyn`'s 2,726.
record["vector_inside_pipeline"] = sum(
    1 for bins in every.values() for name, lines in bins.items() if PIPELINE.search(name)
    for l in lines if VECTOR.search(l))
record["vector_whole_binary"] = {
    binary: sum(1 for lines in bins.values() for l in lines if VECTOR.search(l))
    for binary, bins in every.items()}

# One call's fold result is what the arms must agree on; `single` runs a warm-up
# call and `--reps 1` another, so the printed `sink` is twice that. The record
# quotes the `sink`, which is what the driver prints.
record["fold_sink"] = {}
for kind in range(4):
    seen = set()
    for arm in ("mono", "dyn", "dict"):
        got = run("single", "--shape", "A", "--phase", "full", "--n", "250000",
                  "--variant", arm, "--kind", str(kind), "--reps", "1")
        seen.add(got["sink"])
    if len(seen) != 1:
        raise SystemExit(f"A/full k{kind}: the arms disagree {sorted(seen)}")
    record["fold_sink"][f"k{kind}"] = seen.pop()

for payload, n in (("mix", "50000"), ("thin", "200000")):
    seen = set()
    for arm in ("mono", "dyn", "dict"):
        got = run("single", "--shape", "B", "--payload", payload, "--n", n,
                  "--variant", arm, "--kind", "0", "--reps", "1")
        seen.add(got["digest"])
    if len(seen) != 1:
        raise SystemExit(f"B/{payload}: the arms disagree {sorted(seen)}")
    record[f"digest_{payload}"] = seen.pop()

record["run"] = {
    "started_utc": subprocess.run(["date", "-u", "+%Y-%m-%dT%H:%M:%SZ"],
                                  capture_output=True, text=True).stdout.strip(),
    "head": subprocess.run(["git", "-C", here, "rev-parse", "--short", "HEAD"],
                           capture_output=True, text=True).stdout.strip(),
    "host": subprocess.run(["hostname"], capture_output=True, text=True).stdout.strip(),
    "rounds": None,
}
json.dump(record, open(out, "w"), indent=2)
print(json.dumps(record, indent=1))
PY

echo "=== the build against the record, field by field ==="
python3 - "$HERE/results/inspection.json" "$WORK/inspection.json" <<'PY'
import json, sys

want, got = json.load(open(sys.argv[1])), json.load(open(sys.argv[2]))
bad = []
if not got.get("text_bytes"):
    bad.append("the build produced no binaries")
for key in ("text_bytes", "full_mono_symbols", "indirect_in_full_dyn", "vector_inside_pipeline",
            "vector_whole_binary", "fold_sink", "digest_mix", "digest_thin"):
    if got.get(key) != want.get(key):
        bad.append(f"{key}: build {got.get(key)!r}, record {want.get(key)!r}")
    else:
        print(f"  {key}: ok")
if bad:
    print("\n".join(bad), file=sys.stderr)
    print("the source tree no longer builds the binaries the record measured", file=sys.stderr)
    sys.exit(2)
PY

if [ "${SKIP_MEASURE:-0}" = "1" ]; then
  echo "fingerprints match; SKIP_MEASURE=1 so nothing was timed"
  exit 0
fi

echo "=== the matrix, $ROUNDS rounds per stage ==="
rm -f "$WORK/raw.jsonl"
python3 "$HERE/collect.py" --rounds "$ROUNDS" --inner 3 --out "$WORK/raw.jsonl"

# An empty or half-written matrix is not a measurement, and `analyse.py` without rows
# is a crash rather than a verdict: refuse here, before anything is pooled.
if [ ! -s "$WORK/raw.jsonl" ]; then
  echo "collect.py wrote no rows" >&2
  exit 3
fi
python3 - "$WORK/raw.jsonl" <<'PY'
import json, sys
rows = [json.loads(l) for l in open(sys.argv[1])]
timing = [r for r in rows if r.get("kind") == "timing" and r.get("rows")]
rss = [r for r in rows if r.get("kind") == "rss" and r.get("cells")]
print(f"the fresh run: {len(timing)} timing records, {len(rss)} rss records")
if not timing or not rss:
    print("the matrix resolved to nothing: a run with no rows is not a measurement",
          file=sys.stderr)
    sys.exit(3)
PY

python3 "$HERE/analyse.py" --raw "$WORK/raw.jsonl" --out "$WORK/summary.json" > "$WORK/analysis.txt"
python3 - "$WORK" "$ROUNDS" <<'PY'
import json, sys
run = json.load(open(f"{sys.argv[1]}/inspection.json"))
run["run"]["rounds"] = int(sys.argv[2])
json.dump(run, open(f"{sys.argv[1]}/inspection.json", "w"), indent=2)
PY
tail -12 "$WORK/analysis.txt"

python3 - "$HERE/results/summary.json" "$WORK/summary.json" <<'PY'
import statistics, sys, json

want, got = json.load(open(sys.argv[1])), json.load(open(sys.argv[2]))
bad = []
if not got.get("ratios") or not got.get("rss_mb"):
    print("the fresh run resolved to no cells", file=sys.stderr)
    sys.exit(3)

print("\nfresh paired ratio beside the record (wall time is not claimable on a busy host):")
for key in sorted(got["ratios"]):
    fresh, was = got["ratios"][key]["median"], (want["ratios"].get(key) or {}).get("median")
    print(f"  {key:24s} {fresh:6.2f}   record {was if was is None else round(was, 2)}")

# The published claim a busy host cannot move: peak RSS is the same across arms.
print("\npeak RSS across arms, fresh run (the record's claim is that these are equal):")
for stage in ("A/full", "A/proc", "B/mix", "B/thin"):
    vals = {arm: got["rss_mb"][f"{stage}/k0/{arm}"] for arm in ("mono", "dyn", "dict")
            if f"{stage}/k0/{arm}" in got["rss_mb"]}
    if len(vals) != 3:
        bad.append(f"{stage}: {len(vals)} of 3 arms reported an RSS")
        continue
    spread = max(vals.values()) / min(vals.values())
    flag = "ok" if spread <= 1.02 else "SPREAD"
    print(f"  {stage:8s} {', '.join(f'{k} {v:.2f}' for k, v in vals.items())}"
          f"  spread {spread:.3f}  {flag}")
    if spread > 1.02:
        bad.append(f"{stage}: RSS spread {spread:.3f} across arms, record says equal")

# The other published claim, as a magnitude: dispatch-dominated loops pay, a codec
# that does real work per item does not.
for kind in range(4):
    key = f"A/proc/k{kind}/dict"
    fresh = got["ratios"].get(key, {}).get("median")
    if fresh is None or fresh < 1.35:
        bad.append(f"{key}: fresh median {fresh}, the record's dispatch-only phase is >2x for "
                   f"three of four kinds")
for key in ("B/mix/k0/dict", "B/thin/k0/dict", "B/mix/k0/dyn", "B/thin/k0/dyn"):
    fresh = got["ratios"].get(key, {}).get("median")
    if fresh is None or not 0.7 <= fresh <= 1.35:
        bad.append(f"{key}: fresh median {fresh}, the record has serialisation inside the noise")

if bad:
    print("\n".join(bad), file=sys.stderr)
    print("the fresh run does not carry the record's claims", file=sys.stderr)
    sys.exit(3)
print("\nreproduced: fingerprints, RSS parity and the ratio magnitudes")
PY
