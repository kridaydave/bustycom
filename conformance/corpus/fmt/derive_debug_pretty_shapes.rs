// kind = "pass"
// stdout = "Tup(1, \"x\")\nTup(\n    1,\n    \"x\",\n)\nUnit\nUnit\nNamed { a: 1, b: [2, 3] }\nNamed {\n    a: 1,\n    b: [\n        2,\n        3,\n    ],\n}\nTup(4, true)\nTup(\n    4,\n    true,\n)\n"
// exit = 0
//
// A derived `Debug` in the three shapes a derive writes: a tuple struct, a unit
// variant and a named variant with an array field. Two things are pinned here
// that only a derive reaches. The tuple struct's plain form has no space before
// its `)` — the named shape's trailing space belongs to ` }` — and an enum
// payload is bound by reference out of `match self`, so a container payload has
// to be walked through the dereference (`(*v1).iter()`) rather than the binding,
// which typeck refuses with "indexing `&{array}`".
// ---
#[derive(Debug)]
struct Tup(i64, &'static str);

#[derive(Debug)]
enum E {
    Unit,
    Named { a: i64, b: [i64; 2] },
    Tup(i64, bool),
}

fn main() {
    println!("{:?}", Tup(1, "x"));
    println!("{:#?}", Tup(1, "x"));
    println!("{:?}", E::Unit);
    println!("{:#?}", E::Unit);
    println!("{:?}", E::Named { a: 1, b: [2, 3] });
    println!("{:#?}", E::Named { a: 1, b: [2, 3] });
    println!("{:?}", E::Tup(4, true));
    println!("{:#?}", E::Tup(4, true));
}
