// kind = "pass"
// stdout = "false\ntrue\ntrue\nfalse\ntrue\nfalse\nfind 1\nfind 8\nstrip [llo w\u00f6rld]\ntrue\n1\n"
// exit = 0
// ---
fn main() {
    let t = "héllo wörld";
    println!("{}", t.starts_with('é'));
    println!("{}", t.starts_with('h'));
    println!("{}", t.ends_with('d'));
    println!("{}", t.ends_with('é'));
    println!("{}", t.contains('é'));
    println!("{}", t.contains('x'));
    match t.find('é') {
        Some(i) => println!("find {}", i),
        None => println!("absent"),
    }
    match t.find('ö') {
        Some(i) => println!("find {}", i),
        None => println!("absent"),
    }
    match t.strip_prefix("hé") {
        Some(rest) => println!("strip [{}]", rest),
        None => println!("nostrip"),
    }
    println!("{}", "😀ab".starts_with('😀'));
    println!("{}", "a😀b".find('😀').unwrap());
}
