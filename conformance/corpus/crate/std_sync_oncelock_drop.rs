// kind = "pass"
// stdout = "false\ndone\n"
// exit = 0
// ---
// A `OnceLock` drops what it holds, and only when it holds something. The cell is
// allocated by the first `set` rather than by `new`, so a value nobody wrote holds
// null and the release has to ask before it frees — which is the whole difference
// from a `Mutex`, whose cell always exists.
//
// Both states are here on purpose: an empty `OnceLock<String>` dropped untouched, a
// written one holding a `String`, and a scalar cell read back through `get` so the
// printed line is the lock's own answer. A release that freed a null would be safe
// and silent; one that dropped a value the cell never had would print the wrong
// line or take the process down here.
//
// The value itself cannot be printed back: `get()` on a `OnceLock<String>` is
// refused (`&{type parameter}` cannot be dereferenced — the element-substitution
// wall), which is why this case pins the lock's surface and the release is pinned
// by `allocs == frees` under valgrind on the neighbouring loop: `402 allocs, 402
// frees, in use at exit: 0 bytes in 0 blocks`, against `402 allocs, 2 frees` and
// `6,600 (4,800 direct, 1,800 indirect) bytes in 400 blocks` before.
use std::sync::OnceLock;

fn main() {
    let empty: OnceLock<String> = OnceLock::new();
    let _ = empty;
    let text: OnceLock<String> = OnceLock::new();
    let _ = text.set(String::from("once text"));
    let n: OnceLock<i64> = OnceLock::new();
    let _ = n.set(3);
    println!("{}", n.get().is_none());
    println!("done");
}
