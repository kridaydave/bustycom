// `Option::is_some_and` takes its receiver by value, so a payload that owns a
// buffer moves into the closure and the binding is gone afterwards — rustc's
// E0382 on the second call.
fn main() {
    let o: Option<String> = Some(String::from("ab"));
    let r = o.is_some_and(|v| v.len() == 2);
    println!("{} {}", r, o.unwrap());
}
