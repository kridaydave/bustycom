// kind = "pass"
// stdout = "0 0 1 2\ntab matches\nraw matches\nab\nq\nnot a match\n"
// exit = 0
//
// A `&str` literal as a pattern: `match sym { "_" | "super" | … => … }`, which is
// `proc-macro2`'s `ident_any` (its `parse.rs:308`) and the shape a lexer writes
// whenever it decides whether a text is a keyword. The test is the byte
// comparison `==` makes between two `&str`s, so the escapes are the text's own
// bytes and a raw spelling is the same literal.
//
// The answers are what keeps an always-true test out: `"Self"` and `"r#"` are not
// `"x"`, a single literal arm has to miss, and the last line is a text the
// pattern does not name falling through to `_`. A pattern is not exhaustive over
// `&str`, so each `match` here writes the `_` rustc asks for.
//
// Every arm above answered `BUSTY002 the pattern `"_"` is not implemented in this
// build` before this case existed.
// ---
fn classify(sym: &str) -> u8 {
    match sym {
        "_" | "super" | "self" | "Self" | "crate" => 0,
        "r#" => 1,
        _ => 2,
    }
}

fn main() {
    println!(
        "{} {} {} {}",
        classify("_"),
        classify("Self"),
        classify("r#"),
        classify("x")
    );

    match "a\tb" {
        "a\tb" => println!("tab matches"),
        _ => println!("tab differs"),
    }
    match r"raw" {
        r"raw" => println!("raw matches"),
        _ => println!("raw differs"),
    }

    let text = "b";
    if let "a" | "b" = text {
        println!("ab");
    } else {
        println!("neither");
    }

    let found: Option<&str> = Some("q");
    match found {
        Some("q") => println!("q"),
        Some(_) => println!("other payload"),
        None => println!("none"),
    }

    match text {
        "c" => println!("c"),
        _ => println!("not a match"),
    }
}
