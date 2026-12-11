// kind = "pass"
// stdout = "'hello world'\ntrue\ntrue\ntrue\nfalse\ntrue\n''\n"
// exit = 0
// ---
fn main() {
    let s = "  hello world  ";
    println!("'{}'", s.trim());
    println!("{}", s.trim().starts_with("hello"));
    println!("{}", s.trim().ends_with("world"));
    println!("{}", s.contains("ell"));
    println!("{}", s.trim().contains("xyz"));
    let e = "";
    println!("{}", e.starts_with(""));
    println!("'{}'", e.trim());
}
