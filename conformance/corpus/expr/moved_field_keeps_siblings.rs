// kind = "pass"
// stdout = "drop 1\n8\n"
// exit = 0
//
// One field moves out of a two-field struct and the other is still the parent's to
// release: the cut empties the moved field's slot alone, so the destructor runs once
// for the field that stayed and the buffer the move took is freed by its new owner.
// ---
struct N {
    id: i64,
}

impl Drop for N {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

struct H {
    keep: N,
    take: Vec<u8>,
}

impl H {
    fn into_bytes(self) -> Vec<u8> {
        self.take
    }
}

fn main() {
    let h = H { keep: N { id: 1 }, take: vec![5u8; 8] };
    let v = h.into_bytes();
    println!("{}", v.len());
}
