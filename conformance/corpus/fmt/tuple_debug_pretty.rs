// kind = "pass"
// stdout = "(1, true)\n(\n    1,\n    true,\n)\n(\n    1,\n)\n(\n    (\n        1,\n        2,\n    ),\n    [\n        3,\n        4,\n    ],\n)\n(\n    \"a\",\n    1.5,\n    'c',\n)\n"
// exit = 0
//
// The alternate form of a tuple's `{:?}`. A tuple's parts are a flat stream in
// the format expression — one part per member — so the printer marks the open,
// each member and the close; that is what lets a one-element tuple keep the
// comma it needs in both forms, and a nested tuple indent from its own depth
// rather than the outer one's.
// ---
fn main() {
    let pair = (1i64, true);
    println!("{:?}", pair);
    println!("{:#?}", pair);
    let one = (1i64,);
    println!("{:#?}", one);
    let nested = ((1i64, 2), [3i64, 4]);
    println!("{:#?}", nested);
    let mixed = ("a", 1.5f64, 'c');
    println!("{:#?}", mixed);
}
