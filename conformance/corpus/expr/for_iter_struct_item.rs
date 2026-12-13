// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// A struct element read through a borrowed sequence is a reference to the element
// in place, by both spellings: the ampersand before the vector and the vector's own
// iter method. The field is read through that reference, so a field write would be
// refused exactly where rustc refuses it.
// ---
struct P {
    v: i32,
}

fn main() {
    let s = vec![P { v: 1 }, P { v: 2 }];
    let mut total = 0;
    for p in &s {
        total += p.v;
    }
    for q in s.iter() {
        total += q.v;
    }
    println!("{}", total);
}
