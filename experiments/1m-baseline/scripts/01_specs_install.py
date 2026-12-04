import subprocess, os, json
def sh(c, env=None):
    p = subprocess.run(c, shell=True, capture_output=True, text=True, env=env)
    return p.returncode, p.stdout, p.stderr
print("=== specs ===", flush=True)
rc,o,e = sh('free -m; echo ---; nproc; echo ---; df -h /content /tmp / | head -5; echo ---; grep -m1 "model name" /proc/cpuinfo; echo ---; python3 -V; echo ---; uname -a')
print(o, e, flush=True)
print("=== before ===", sh('which rustc cargo rustup; ls ~/.cargo/bin 2>&1') , flush=True)
print("=== install rustup 1.96.1 ===", flush=True)
inst = ('curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rustup.sh && '
        'sh /tmp/rustup.sh -y --profile minimal --default-toolchain 1.96.1 --no-modify-path')
rc,o,e = sh(inst)
print("rc", rc, flush=True); print(o[-3000:], flush=True); print("ERR", e[-3000:], flush=True)
env = dict(os.environ)
env["PATH"] = os.path.expanduser("~/.cargo/bin") + ":" + env["PATH"]
print("=== after ===", flush=True)
print(sh('~/.cargo/bin/rustc -Vv; ~/.cargo/bin/cargo -V; ~/.cargo/bin/rustup show', env=env), flush=True)
