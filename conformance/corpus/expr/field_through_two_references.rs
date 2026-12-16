// kind = "pass"
// stdout = "11 22 33\n7 8\n22\n"
// exit = 0
// ---
// A field read through two reference layers, in a body that owns no value of the
// struct. `(*q).b` on a `&&Three` printed the **first** field where rustc prints the
// one named — every index addressed member zero — because the module's type walk
// followed a captured address and a box to their pointee but not a reference row's,
// so a body that only ever saw `Three` through two `&`s declared no `%adt` for it
// and the native encoder answers a zero offset for a name it does not hold. `main`
// of the same program read the right field, which is what made the defect look
// call-depth dependent: `main` also builds a `Three` of its own.
//
// The same program was a `BUSTY001` under `BUSTY_BACKEND=llvm`, whose module text
// said `base element of getelementptr must be sized` for the `%adt` it never
// declared — the two arms disagreeing on one program is the finding, not a second
// bug. `expr/iter_chain_borrowed_element.rs` is the corpus row that could not
// declare its predicate's parameter as `&Item` until this read was right.
struct Three {
    a: i64,
    b: i64,
    c: i64,
}

struct Pair {
    one: Three,
    two: i64,
}

fn all(q: &&Three) {
    println!("{} {} {}", (*q).a, (*q).b, (*q).c);
}

fn nested(q: &&Pair) {
    println!("{} {}", (*q).one.b, (*q).one.c);
}

fn through_a_closure(q: &&Three) -> i64 {
    let read = || (*q).b;
    read()
}

fn main() {
    let t = Three { a: 11, b: 22, c: 33 };
    let one = &t;
    all(&one);
    let p = Pair { one: Three { a: 4, b: 7, c: 8 }, two: 9 };
    let pref = &p;
    nested(&pref);
    println!("{}", through_a_closure(&one));
}
