// Editing and inspecting an owned string, which is most of what a CLI does.
fn main() {
    let raw = "  hello, world  ";
    println!("[{}]", raw.trim());
    println!("{}", raw.contains("world"));
    println!("{}", raw.replace("world", "there"));
    for part in "a,b,c".split(',') {
        println!("{}", part);
    }
    let mut owned = String::from("hi");
    owned.push_str(" there");
    owned.push('!');
    println!("{} {}", owned, owned.len());
    println!("{} {}", owned.starts_with("hi"), owned.ends_with('!'));
}
