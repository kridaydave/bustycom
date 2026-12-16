// kind = "pass"
// stdout = "moved 1\ndrop 1\n"
// exit = 0
//
// The box moved out of the field owns a value with a destructor, so the cut has to
// leave the parent's release with nothing to follow rather than a zero address to
// follow: the word is read before it is used, and the destructor and the `free`
// behind it are the branch a zeroed box does not take. Delete that read and this
// program runs `Noisy::drop` on the null address, because the parent's glue still
// walks the field the move took.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

struct Holder {
    n: Box<Noisy>,
}

fn main() {
    let h = Holder { n: Box::new(Noisy { id: 1 }) };
    let out = h.n;
    println!("moved {}", out.id);
}
