// kind = "pass"
// stdout = "[hello] []\n0 true\n0 0\n"
// exit = 0
// ---
// `mem::take` on a `&mut String`, the shape the crates write constantly and this
// build refused: `take` is rustc's `replace(dest, T::default())`, and with no
// `Default` to call the destination is filled with zeros. For a `String` that is
// exactly an empty one — a null buffer, zero length, zero capacity — so the
// taken value keeps the original bytes and the emptied binding is a real empty
// that `len`/`is_empty` read correctly. The second half takes an already-empty
// `String`, which must stay empty.
use std::mem;

fn main() {
    let mut s = String::from("hello");
    let taken = mem::take(&mut s);
    println!("[{}] [{}]", taken, s);
    println!("{} {}", s.len(), s.is_empty());
    let mut fresh = String::new();
    let also = mem::take(&mut fresh);
    println!("{} {}", also.len(), fresh.len());
}
