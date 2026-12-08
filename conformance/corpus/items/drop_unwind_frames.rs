// kind = "pass"
// stdout = "take 1\ndrop 1\nin callee\ndrop 30\ndrop 2\n"
// exit = 101
//
// A panic unwinds the frames above it: the callee's own local goes first, then
// the calling frame's, newest first. A value that was moved into the callee is
// not released again by the caller that gave it away.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn take(x: Noisy) {
    println!("take {}", x.id);
}

fn boom() {
    let c = Noisy { id: 30 };
    println!("in callee");
    panic!("boom");
}

fn main() {
    let a = Noisy { id: 1 };
    let b = Noisy { id: 2 };
    take(a);
    boom();
}
