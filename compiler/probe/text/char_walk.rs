// Walking a string by char index and by separator, without `lines`.
fn main() {
    let text = "ab-cd";
    for (i, c) in text.char_indices() {
        println!("{i}{c}");
    }
    let parts: Vec<&str> = text.split('-').collect();
    println!("{:?} {}", parts, parts.len());
    println!("{:?}", "a b  c".split(' ').nth(1));
    println!("{:?} {}", text.find('c'), text.contains("b-"));
}
