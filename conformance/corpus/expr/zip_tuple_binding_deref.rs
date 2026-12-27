// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A pair-destructured `for` over `chars.zip(v.iter())` binds the second name to
// the reference the zip hands it (`&Span`), so `*span` is an ordinary dereference.
// The pair-destructuring path marked every second binding an item view (a copy the
// build made for `enumerate`), which made `*span` read as `&Span`.
// ---
#[derive(Clone, Copy)]
struct Span(pub u8);

fn main() {
    let v = [Span(1), Span(2)];
    let mut n = 0u64;
    for (_ch, span) in "ab".chars().zip(v.iter()) {
        n = n + (*span).0 as u64;
    }
    println!("{}", n);
}
