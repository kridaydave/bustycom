// kind = "pass"
// stdout = "drop 2\n"
// exit = -6
//
// A destructor that panics while the stack is already unwinding is rustc's abort,
// not a second unwind: the newer local's destructor runs first and prints, and the
// older one's panic ends the process with SIGABRT. The two compilers agree on the
// stdout and on the signal, so the status is recorded as the `-6` a run of the
// binary reports rather than as a message on stderr no rig compares.
// ---
struct Loud {
    id: i64,
}

impl Drop for Loud {
    fn drop(&mut self) {
        if self.id == 1 {
            panic!("again");
        }
        println!("drop {}", self.id);
    }
}

fn main() {
    let a = Loud { id: 1 };
    let b = Loud { id: 2 };
    panic!("first");
}
