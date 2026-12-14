// kind = "pass"
// stdout = "kept alive\n"
// exit = 0
//
// `ManuallyDrop` is the type that declines the release its payload owns: the
// wrapper goes out of scope here and the `Drop` impl on what it holds must not
// run. A wrapper built as a plain struct over `T` prints `drop 1` here, which is
// the wrong program — the type exists to suppress exactly that.
// ---
use core::mem::ManuallyDrop;

struct Noisy(i64);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let kept = ManuallyDrop::new(Noisy(1));
    let still = kept;
    let _ = still;
    println!("kept alive");
}
