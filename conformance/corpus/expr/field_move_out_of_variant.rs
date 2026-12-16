// kind = "pass"
// stdout = "fallback 3\n"
// exit = 0
// ---
// Moving a field out of a struct whose field is a *tagged* enum. The cut that
// empties the slot is judged by what the zeroes leave behind, and zeroing a tagged
// value names the variant whose tag is `0`: only that variant is ever released
// afterwards, because the field that was taken was handed to the new owner. Checking
// every variant instead refused this shape on the `String` the second variant owns —
// proc-macro2's `TokenTree::Group(group) => group.inner` over its
// `Compiler(_) | Fallback(_)` enum. The value taken is the second variant, so a rule
// that only looked at the first would print nothing; the answer is `fallback 3`.
enum Payload {
    Compiler(u32),
    Fallback(Bag),
}

struct Bag {
    text: String,
    weight: u8,
}

struct Wrapper {
    inner: Payload,
}

fn main() {
    let w = Wrapper { inner: Payload::Fallback(Bag { text: String::from("fallback"), weight: 3 }) };
    let inner = w.inner;
    match inner {
        Payload::Fallback(bag) => println!("{} {}", bag.text, bag.weight),
        Payload::Compiler(n) => println!("compiler {n}"),
    }
}
