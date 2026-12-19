// kind = "pass"
// stdout = "20 30\n20 30\n3\n2\n5\nbcd\nbcd\n2\n2\n"
// exit = 0
//
// A slice indexed by a **range value** rather than a range written in place:
// `let r = 1..3; &v[r]` is rustc's `Index<Range<usize>>` exactly as `&v[1..3]`
// is, and `csv` writes it (`&self.0.fields[range]`, where `bounds.get` answers
// the range by value). The first two lines print the same three bytes through
// both spellings, run side by side so a divergence between them is visible
// rather than described.
//
// The rest are the shapes the impl is reached through and must not lose: the
// open-ended `RangeFrom`, `RangeTo` and `RangeFull`, a `String` and a `&str`
// sliced by a value, and a `Vec` reached through a struct field.
// ---
struct Wrapper {
    v: Vec<u8>,
}

fn main() {
    let v: Vec<u8> = vec![10, 20, 30, 40, 50];
    let r = 1..3;
    let by_value: &[u8] = &v[r];
    let written: &[u8] = &v[1..3];
    println!("{} {}", by_value[0], by_value[1]);
    println!("{} {}", written[0], written[1]);

    let from = 2..;
    println!("{}", (&v[from]).len());
    let to = ..2;
    println!("{}", (&v[to]).len());
    let all = ..;
    println!("{}", (&v[all]).len());

    let text = String::from("abcdef");
    let t = 1..4;
    println!("{}", &text[t]);

    let lit = "abcdef";
    let u = 1..4;
    println!("{}", &lit[u]);

    let w = Wrapper { v: vec![7, 8, 9] };
    let s = 1..3;
    println!("{}", (&w.v[s]).len());
    println!("{}", w.v[1..3].len());
}
