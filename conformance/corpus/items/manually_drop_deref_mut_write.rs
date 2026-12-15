// kind = "pass"
// stdout = "3\n4\nfree 4\nfree 1\n0\n"
// exit = 0
//
// `&mut *m` is a write to the payload in place, and `mem::replace(&mut *m, …)` is a
// move out through the same place: the length goes `3` → `4` without the payload
// ever leaving the wrapper, and then two payloads are handed back to the program,
// which frees each buffer exactly once (`free 4`, `free 1`). The wrapper itself
// still frees nothing at the end of the scope — the empty payload it holds at exit
// would print `free 0` if its glue ran, and a build that freed a buffer the program
// had already given back would free it twice. Under valgrind both this case's
// binary and the read case's are clean: no invalid free and no leak.
// ---
use core::mem::ManuallyDrop;
use core::mem::drop;
use core::mem::replace;

struct Held {
    bytes: Vec<u8>,
}

impl Drop for Held {
    fn drop(&mut self) {
        println!("free {}", self.bytes.len());
    }
}

fn main() {
    let start = Held { bytes: vec![1u8, 2, 3] };
    let mut slot = ManuallyDrop::new(start);
    let seen: &Held = &*slot;
    println!("{}", seen.bytes.len());
    {
        let held: &mut Held = &mut *slot;
        held.bytes.push(4);
    }
    let seen: &Held = &*slot;
    println!("{}", seen.bytes.len());
    let fresh: Vec<u8> = vec![9u8];
    let next = Held { bytes: fresh };
    let taken = replace(&mut *slot, next);
    drop(taken);
    let empty: Vec<u8> = Vec::new();
    let last = replace(&mut *slot, Held { bytes: empty });
    drop(last);
    let seen: &Held = &*slot;
    println!("{}", seen.bytes.len());
}
