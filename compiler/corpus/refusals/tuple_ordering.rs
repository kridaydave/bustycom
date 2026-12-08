// A tuple's ordering is rustc's `PartialOrd`: this build lowers equality only.
fn main() {
    let a = (1u8, 2u8);
    let b = (1u8, 3u8);
    println!("{}", a < b);
}
