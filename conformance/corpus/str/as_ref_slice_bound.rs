// kind = "pass"
// stdout = "65\n"
// exit = 0
//
// `str: AsRef<[u8]>` holds at an unsized type parameter's bound, and the byte
// slice the bound names is the view a `&str` reads through `.as_ref()`
// ---
fn byte<S: AsRef<[u8]> + ?Sized>(s: &S, idx: usize) -> u8 {
    let s = s.as_ref();
    if idx < s.len() {
        s[idx]
    } else {
        0
    }
}

fn main() {
    let text: &str = "ABC";
    println!("{}", byte(text, 0));
}
