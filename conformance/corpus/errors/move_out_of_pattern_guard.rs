// kind = "error"
// code = "E0507"
//
// A guard that moves what the pattern bound: `eat(x)` takes the payload by value,
// and the arm's body then reads `x` again. rustc freezes the pattern's bindings for
// the guard — it runs once per value the arm considers, and the body runs after it —
// so this is `E0507: cannot move out of `x` in pattern guard`.
//
// This build accepted it and aborted at run time with `free(): double free detected
// in tcache 2`: the guard's call took the payload's three words and the arm's body
// read the same header, so the buffer was released twice. Found by BUST-499 and
// taken here because the guard path is this unit's.
//
// The rows beside it are the direction that must keep working: a guard that only
// reads a binding (`x.len() > 1`, `*n > 2`) still runs, and the arm's body may move
// what the guard read.
// ---
fn eat(v: Option<String>) -> usize {
    v.map(|s| s.len()).unwrap_or(0)
}

fn main() {
    let o: Option<String> = Some(String::from("abcdefgh"));
    match o {
        Some(x) if eat(Some(x)) > 100 => println!("big"),
        Some(x) => println!("small {}", x.len()),
        None => println!("none"),
    }
}
