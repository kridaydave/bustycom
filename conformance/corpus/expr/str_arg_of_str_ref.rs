// kind = "pass"
// stdout = "found\n"
// exit = 0
// ---
// `&&str` in a `&str` position: rustc's deref coercion, `&V` to `&U` where `V`'s
// own dereference reaches `U`. An iterator over an array of `&str` hands its
// closure a `&&str`, so `["a", "b"].iter().any(|p| s.starts_with(p))` — proc-macro2's
// identifier guard — is this shape, and it was refused as a type mismatch with the
// two types named. The second call is the same coercion reached through a binding
// whose parameter is written `&&str`.
fn starts(prefix: &&str, text: &str) -> bool {
    text.starts_with(prefix)
}

fn main() {
    let s = "r#ident";
    let prefix = "r#";
    let hit = ["r\"", "b\"", "r#" as &str].iter().any(|p| s.starts_with(p));
    if hit && starts(&prefix, s) {
        println!("found");
    }
}
