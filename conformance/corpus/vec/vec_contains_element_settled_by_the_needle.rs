// kind = "pass"
// stdout = "1\ntrue false\nfalse true\n"
// exit = 0
//
// The element a `contains` walks is settled by the needle when the vector was
// bound open, which is `clap_builder`'s `unroll_args_in_group`
// (`src/builder/command.rs:5068`): `let mut args = vec![];` then `args.contains(n)`
// inside the loop that also `push`es. rustc unifies `&T` with the needle's type,
// exactly as a `push` argument settles it, so the walk's element is `Id` and not
// a type parameter left open at the call.
//
// The element here is `clap_builder`'s own shape — a newtype over a struct over
// an enum whose variants are a `&'static str` and a `Box<str>` — so the
// comparison is the derived `PartialEq` of a type this crate declares, not the
// runtime's byte rule for numbers and text. The needle is passed as the `&Id`
// binding the loop holds, which is the spelling clap writes; `&needle` would be
// the shape `vec/vec_contains_element_shapes.rs` already pins.
//
// The third line asks the settled vector about a value it does not hold and one
// it does, so a walk that answered by the slot's address instead of the element's
// equality cannot pass by printing `true` twice.
//
// This wall was briefly misreported on 20 Dec: a `bustc` built before
// `1d9fb3ee5` refused the call as `a `Vec` method this build does not implement
// (`contains`)`, an `UNIMPLEMENTED_VEC_METHODS` sentence whose list no longer
// names `contains`, and `clap_builder` was read as stopping there when its real
// first wall is `src/builder/os_str.rs:179`. A reader who greps for that sentence
// has found a binary older than this case's shape, not a wall — check the
// `build-manifest.json` beside the binary before trusting its verdict.
// ---
#[derive(Clone, PartialEq)]
enum Name {
    Static(&'static str),
    Owned(Box<str>),
}

#[derive(Clone, PartialEq)]
struct Id {
    name: Name,
}

fn main() {
    let group = Id { name: Name::Static("g") };
    let mut taken = vec![];
    let n = &group;
    if !taken.contains(n) {
        taken.push(n.clone());
    }
    println!("{}", taken.len());

    let owned = Id { name: Name::Owned(Box::from("o")) };
    let mut ids: Vec<Id> = vec![];
    ids.push(owned.clone());
    println!("{} {}", ids.contains(&owned), ids.contains(&group));

    let probe = Id { name: Name::Static("p") };
    println!("{} {}", taken.contains(&probe), taken.contains(&group));
}
