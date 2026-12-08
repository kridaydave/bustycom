// One element past the bound, in the cheap element: `llc` survives 65535 and
// crashes in instruction selection at 65536, whatever the element's width.
fn main() {
    let a = [0i8; 65536];
    println!("{}", a[0]);
}
