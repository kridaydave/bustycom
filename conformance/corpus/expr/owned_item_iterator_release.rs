// kind = "pass"
// stdout = "2 2\n"
// exit = 0
//
// An iterator value whose items take a buffer with them: a function answering
// `impl Iterator<Item = String>` from `a.iter().map(|l| l.to_string())`, which is
// clap_builder's `possible_values()`. The chain materialises the built `String`s,
// so a walk of the value hands each item out of that sequence — `count` at a call's
// answer, and an adapter plus a `collect` over one. A walk that borrows the
// sequence instead hands the item's words on while the sequence still names them,
// and both sites free the item's buffer: the program printed the right numbers and
// then aborted in `free()` ("double free detected in tcache 2").
// ---
fn names<'a>(a: &'a [&'a str]) -> impl Iterator<Item = String> + 'a {
    a.iter().map(|l| l.to_string())
}

fn main() {
    let a = ["x", "y"];
    let kept: Vec<String> = names(&a).map(|s| s).collect();
    println!("{} {}", names(&a).count(), kept.len());
}
