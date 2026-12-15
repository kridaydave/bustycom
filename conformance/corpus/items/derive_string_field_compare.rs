// kind = "pass"
// stdout = "true false false false\ntrue true\ntrue\n"
// exit = 0
//
// `#[derive(PartialEq)]` over an owning `String` field: rustc's expansion compares
// the two texts, so a value and its copy are equal and any differing byte — a
// changed letter, a trailing space, a different length — is not. The derive refused
// this by name until the comparison it emits could be a text comparison
// (`BUSTY002: … this build compares integers, `bool`, `char`, `&str` and types with
// their own `PartialEq` impl, and has none for this one yet` about a `String`,
// which has one).
//
// The second field is there so the walk's order is visible: `d` differs only in
// `n`, which is read only because the text agreed, and a walk that short-circuited
// on the wrong field would answer the same — so the third line puts the empty
// string against `String::new()`, where a comparison that read a length or an
// address instead of the bytes would still answer `true` only here.
// ---
#[derive(PartialEq, Eq)]
struct Name {
    text: String,
    n: u64,
}

fn main() {
    let a = Name { text: String::from("ana"), n: 1 };
    let b = Name { text: String::from("ana"), n: 1 };
    let c = Name { text: String::from("ane"), n: 1 };
    let d = Name { text: String::from("ana"), n: 2 };
    let e = Name { text: String::from("ana"), n: 1 };
    let f = Name { text: String::from("ana "), n: 1 };
    println!("{} {} {} {}", a == b, a == c, a == d, a == f);
    println!("{} {}", a != c, e == a);
    println!("{}", String::from("") == String::new());
}
