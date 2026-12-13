// kind = "pass"
// stdout = "4 7\n"
// exit = 0
//
// The same partial move out of a by-value *parameter* rather than `self`: `h.v` is
// the only field of the value the frame owns, and the frame's drop must release
// nothing for it. Before the move was cut out of the place, the copy and the
// parameter's glue both freed the buffer — `free(): double free detected`.
// ---
struct Holder {
    v: Vec<u8>,
}

fn take(h: Holder) -> Vec<u8> {
    h.v
}

fn main() {
    let h = Holder { v: vec![7u8; 4] };
    let v = take(h);
    println!("{} {}", v.len(), v[0]);
}
