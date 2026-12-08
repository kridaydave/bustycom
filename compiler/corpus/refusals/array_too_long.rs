// A repeat longer than this build lays out: `llc` survives 65535 elements and
// crashes in instruction selection on one more, whatever the element's width, and
// rustc accepts the length. That is why the bound is a named divergence.
fn main() {
    let a: [i64; 2000000] = [0; 2000000];
    println!("{}", a[0]);
}
