// kind = "pass"
// stdout = "cap 32 len 2 first 97\n"
// exit = 0
//
// `String::into_bytes` hands the string's **own allocation** to the vector — the
// block, its length and its capacity, all three words unmoved, not a re-allocation
// of the same bytes at a smaller capacity. A `Vec` from a `String` therefore keeps
// the string's capacity, which is what a program reading `capacity()` sees and what
// rustc prints here (32, not the live length 2).
// ---
fn main() {
    let mut s = String::with_capacity(32);
    s.push_str("ab");
    let v = s.into_bytes();
    println!("cap {} len {} first {}", v.capacity(), v.len(), v[0]);
}
