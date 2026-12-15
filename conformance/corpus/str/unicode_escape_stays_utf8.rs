// kind = "pass"
// stdout = "4 255\n255\n4\n"
// exit = 0
//
// The other half of the split: `\u{…}` in a `str` or a `char` is a codepoint and
// stays that way, so `"\u{ff}"` is the two bytes of its UTF-8 and `'\u{ff}'` is
// 255 as a `char`. A fix that made every literal's escape a raw byte would break
// this case, which is why it is pinned in the same change.
// ---
fn main() {
    let s: &str = "\u{ff}\u{80}";
    println!("{} {}", s.len(), s.chars().next().unwrap() as u32);
    let c = '\u{ff}';
    println!("{}", c as u32);
    let named = "\u{1F600}";
    println!("{}", named.len());
}
