// kind = "pass"
// stdout = "true\n6 6\nfalse\n6 5\n"
// exit = 0
// ---
// A field compared with itself. `a.name == a.name` was refused `E0382` — reading
// the left operand counted as a move of the place the right one then wanted — where
// rustc accepts it and prints `true`. A borrowed operand is the whole answer: the
// comparison looks at the place twice and moves nothing, so both lengths are still
// readable afterwards.
//
// The last two lines are the control beside it: two `String` bindings compared and
// then measured, which answered correctly all along — the defect was specific to a
// struct's field.

struct S {
    name: String,
}

fn main() {
    let a = S { name: String::from("keepme") };
    println!("{}", a.name == a.name);
    println!("{} {}", a.name.len(), a.name.len());
    let s = String::from("keepme");
    let t = String::from("other");
    println!("{}", s == t);
    println!("{} {}", s.len(), t.len());
}
