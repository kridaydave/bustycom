// kind = "error"
// code = "BUSTY002"
// rustc_codes = ["E0277"]
// notes = "busty refuses by name: `contains` on a sequence of `Marker` (a walk asks the element type's own `PartialEq`, and this build cannot reach one for it; the elements are compared by their bytes only when they are numbers, `bool`, `char`, floats or text); rustc answers `E0277` `can't compare `Marker` with `Marker``, required by the bound `T: PartialEq` on `[T]::contains`, so the two codes differ and the divergence is recorded here"
//
// An element with no `PartialEq` is not a sequence `contains` can walk. rustc
// refuses it at the bound — `E0277` "can't compare `Marker` with `Marker`",
// required by `T: PartialEq` on `[T]::contains` — and this build refuses it by
// name, from the same place it decides how to compare an element at all.
//
// The sentence names the set it compares rather than only the element: a reader
// who wrote `contains` on `Vec<Marker>` learns that numbers, `bool`, `char`,
// floats and text are compared by their bytes and that a type of their own needs
// a reachable `PartialEq` — which is the difference between this refusal and the
// `E0277` rustc writes, and the reason it is a `BUSTY002`.
//
// The positive half is `vec/vec_contains_element_shapes.rs`, whose `Id` has a
// derived `PartialEq` and answers correctly: a build that refused every struct
// element would refuse that case too, so the pair pins both directions.
// ---
struct Marker {
    value: u32,
}

fn main() {
    let marks = vec![Marker { value: 1 }, Marker { value: 2 }];
    println!("{}", marks.contains(&Marker { value: 2 }));
}
