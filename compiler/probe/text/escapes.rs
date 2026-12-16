// Escape sequences in string and char literals, and the byte/char counts they produce.
fn main() {
    let tabbed = "a\tb";
    let quoted = "say \"hi\"";
    let escaped = "back\\slash";
    let smile = "\u{263A}";
    let byte = "\x41";
    let newline = 'a';
    println!("{tabbed}");
    println!("{} {}", quoted, escaped);
    println!("{} {} {}", smile, byte, newline);
    println!("{} {}", tabbed.len(), smile.chars().count());
    println!("{:?}", tabbed);
}
