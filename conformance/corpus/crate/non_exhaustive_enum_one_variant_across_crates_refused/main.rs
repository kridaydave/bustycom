// kind = "error"
// code = "E0004"
//
// The same rule as `non_exhaustive_enum_across_crates_refused`, on the enum that
// cannot show it: **one** variant, matched by a one-arm `match` with no wildcard.
// rustc answers `E0004`, because the declaration may grow a second variant this
// crate has never seen.
//
// This is the pair that pinned the shape next door rather than the shape in front of
// it. The two-variant case passed while a single-variant enum's one arm was accepted:
// a variant pattern on a type with one variant is irrefutable, so the cover it wrote
// was "everything" and the exhaustiveness walk never asked whether a variant could be
// missing. The minimum this property can be read at is "at least one variant can be
// missing", not "no variant this crate knows is missing".
// ---
fn main() {
    let s = helper::Shape::Round;
    let n = match s {
        helper::Shape::Round => 1,
    };
    println!("{}", n);
}
