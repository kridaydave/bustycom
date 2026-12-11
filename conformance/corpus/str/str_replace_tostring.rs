// kind = "pass"
// stdout = "a-b-a\na+b+a\nx/y/z\n"
// exit = 0
// ---
fn main() {
    let a = "a-b-a";
    println!("{}", a.to_string());
    println!("{}", a.replace("-", "+"));
    let s = String::from("x.y.z");
    println!("{}", s.replace(".", "/"));
}
