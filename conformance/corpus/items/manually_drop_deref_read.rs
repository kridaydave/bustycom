// kind = "pass"
// stdout = "1 8\n5\ndone\n"
// exit = 0
//
// `ManuallyDrop<T>` reads through to the value it is keeping alive: `&*m` is the
// payload's own place and `*m` on a copy payload is a read of it, which is how a
// program touches the value it has declined to release. The dereference must not
// hand anything anywhere — the wrapper still runs no destructor at the end of the
// scope, so `drop 1` never appears, and the wrapper is still laid out as its
// payload (`8` bytes for a `Noisy` over an `i64`). `&*m` was refused
// `E0614 … cannot be dereferenced` before the two impls rustc declares were
// written; a build that answered it by inventing a temporary payload would print
// `drop 1` before `done`.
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
    {
        let shared: &Noisy = &*kept;
        println!("{} {}", shared.0, core::mem::size_of::<ManuallyDrop<Noisy>>());
    }
    let copy = ManuallyDrop::new(5i64);
    let value = *copy;
    println!("{}", value);
    println!("done");
}
