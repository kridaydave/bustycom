// Walking a string by character index, by line and by separator.
fn main() {
    let text = "ab\ncd\n";
    for (i, c) in text.char_indices() {
        if c == '\n' {
            println!("break at {i}");
        } else {
            println!("{i}{c}");
        }
    }
    let lines: Vec<&str> = text.lines().collect();
    println!("{:?} {}", lines, lines.len());
    let parts: Vec<&str> = "x,y,,z".split(',').collect();
    println!("{:?}", parts);
    println!("{:?}", "a b  c".split(' ').nth(1));
}
