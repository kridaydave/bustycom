// kind = "pass"
// stdout = "Leaves { two: (1, 2), one: (-7,), nested: ((3, 4), true), empty: (), list: [(1, 2), (3, 4)], maybe: Some((5, 6)), fixed: [(7, false), (8, true)], tag: Nested((9, 'z'), false) }\nSome((5, 6))\nPair(1, 2)\nMarker\n"
// exit = 0
//
// A `#[derive(Debug)]` over a tuple leaf. A tuple is its own `Debug` shape —
// elements between parentheses, a one-element tuple keeping its trailing comma,
// the empty tuple written `()`, and a tuple inside a tuple nesting — so the
// derive hands the whole tuple to `{:?}`, which the formatter's lowering already
// writes for any arity. It is not an array (no numbers to walk) and not a struct
// with numeric field names (`(1, 2)` has no `0: `).
//
// The containers matter as much as the leaf: clap_builder's `Command` field is
// `aliases: Vec<(Str, bool)>`, so the tuple arrives as a vector's element and
// prints through the element type's own `Debug` one container down.
// ---
#[derive(Debug)]
enum Tag {
    Pair(u8, u8),
    Nested((u8, char), bool),
    Marker,
}

#[derive(Debug)]
struct Leaves {
    two: (u8, u8),
    one: (i64,),
    nested: ((u8, u8), bool),
    empty: (),
    list: Vec<(u8, u8)>,
    maybe: Option<(u8, u8)>,
    fixed: [(u8, bool); 2],
    tag: Tag,
}

fn main() {
    let mut list: Vec<(u8, u8)> = Vec::new();
    list.push((1, 2));
    list.push((3, 4));
    let leaves = Leaves {
        two: (1, 2),
        one: (-7,),
        nested: ((3, 4), true),
        empty: (),
        list,
        maybe: Some((5, 6)),
        fixed: [(7, false), (8, true)],
        tag: Tag::Nested((9, 'z'), false),
    };
    println!("{:?}", leaves);
    println!("{:?}", leaves.maybe);
    println!("{:?}", Tag::Pair(1, 2));
    println!("{:?}", Tag::Marker);
}
