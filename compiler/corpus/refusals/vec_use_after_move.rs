// A vector owns its buffer, so giving it to something else moves it, and reading
// it afterwards is rustc's E0382.
fn main() {
    let mut v: Vec<i32> = Vec::new();
    v.push(1);
    let w = v;
    println!("{} {}", v.len(), w.len());
}
