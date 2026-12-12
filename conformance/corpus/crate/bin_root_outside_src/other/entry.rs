// kind = "pass"
// stdout = "beside the root\n"
// exit = 0
// notes = "the crate root is `[[bin]] path = \"other/entry.rs\"`, so `mod b;` is `other/b.rs`: `b.rs` beside the package root is a decoy neither compiler may read"
// ---
mod b;

fn main() {
    println!("{}", b::VALUE);
}
