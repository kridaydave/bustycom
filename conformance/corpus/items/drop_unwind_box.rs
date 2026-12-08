// kind = "pass"
// stdout = "len 1\ndrop 2\ndrop 7\n"
// exit = 101
//
// What a frame owns at the panic is what it releases: the newest local first, the
// box's pointee through its glue, and the vector's buffer with no output of its
// own. The `free` the vector makes cannot be seen here — no rig counts them — so
// what this case pins is the order the destructors print in.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn main() {
    let b = Box::new(Noisy { id: 7 });
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    let n = Noisy { id: 2 };
    println!("len {}", v.len());
    panic!("box");
}
