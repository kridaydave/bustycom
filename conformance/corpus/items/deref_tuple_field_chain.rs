// kind = "pass"
// stdout = "21\n7\n3\n"
// exit = 0
//
// A place whose last two segments are tuple indices: `t.0.0` once through a user
// `Deref`, `o.0.0` on plain nesting, and `x.a.b` on plain named fields. rustc
// prints `21`, `7` and `3`.
//
// The first line is the one that was refused. `t.0.0` is the token sequence
// `t` `.` `0.0` — the lexer reads the two indices as one float literal — and
// rustc's parser splits that literal part by part after the dot, so the argument
// is an expression at all. A parser that keeps `0.0` a single token finds neither
// an identifier nor an integer where the member belongs and refuses the whole
// invocation by name (`a `println!` whose arguments are not expressions, because
// expected an identifier, found `0.0``). The `let` spelling of the same place
// never showed it: a refused body falls back to the `syn` front end, and only the
// argument list of a macro is judged by the fast parser alone.
//
// The deref is not the ingredient. `o.0.0` on plain nesting was refused the same
// way, and this case keeps it beside the deref so the split is pinned on both.
// A deref-decided field that is itself the base of another field (`w.a.b` where
// `w` reaches `a` through `Deref`) is a separate refusal and still refuses.
// ---
struct Meters(i64);

struct Trip(Meters);

impl std::ops::Deref for Trip {
    type Target = Meters;

    fn deref(&self) -> &Meters {
        &self.0
    }
}

struct Inner(i64);

struct Outer(Inner);

struct Named {
    b: i64,
}

struct Two {
    a: Named,
}

fn main() {
    let t = Trip(Meters(21));
    println!("{}", t.0.0);
    let o = Outer(Inner(7));
    println!("{}", o.0.0);
    let x = Two { a: Named { b: 3 } };
    println!("{}", x.a.b);
}
