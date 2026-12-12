// kind = "pass"
// stdout = "1\n-1\n"
// exit = 0
//
// TLDR: a crate's own `enum Option` is the type its name means; the builtin
// option is reached only through the prelude's spelling.
//
// rustc lets a crate shadow a prelude name, so the shadowed enum is a real type
// with its own variants and `Option::Some`/`Option::None` construct it. The
// unification must not reach past the crate's own declaration: this program
// would print `-1` and `1` for the builtin option's spelling of the same match,
// and it builds the wrong type if the two are merged.
// ---
enum Option<T> {
    Some(T),
    None,
}

fn pick(v: Option<i32>) -> i32 {
    match v {
        Option::Some(n) => n,
        Option::None => -1,
    }
}

fn main() {
    println!("{}", pick(Option::Some(1)));
    println!("{}", pick(Option::None));
}
