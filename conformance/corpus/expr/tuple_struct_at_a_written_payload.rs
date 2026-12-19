// kind = "pass"
// stdout = "5\n9\n"
// exit = 0
//
// A tuple struct's constructor at its own written instantiation: `S::<u16>(5)`
// and `m::Q::<u8>(9)`. The list is the struct's, exactly as it is on an enum's
// variant path (`E::<u8>::V(1)`), and the same door refused both spellings with
// a sentence about a function-item turbofish. The constructor is checked at the
// instantiation the list names, so the field is read back at its written width.
// ---
mod m {
    pub struct Q<T>(pub T);
}

struct S<T>(T);

fn main() {
    let s = S::<u16>(5);
    println!("{}", s.0);
    let q = m::Q::<u8>(9);
    println!("{}", q.0);
}
