// kind = "pass"
// stdout = "false false false false false true\nfalse false true true false true\ntrue true false false false true\n"
// exit = 0
//
// An `Option` of a payload with no comparison instruction of its own — here a
// tuple of floats — is compared by tag, then by the payload's own comparison, and
// that second walk built `>` as `!(a <= b)` exactly as the tuple walk did. A
// payload holding a `NaN` is neither below nor equal, so `Some(NaN) > Some(1.0)`
// answered `true` where rustc answers `false`, and `>=` with it. Both now ask the
// payload's own greater-than.
//
// Line two is the guard: `Some(_) > None` must stay `true` — an empty right option
// is below every set one — so the tag rule is not the payload's answer. Line three
// is the same rule from the other side: `None` is below `Some`, and nothing is
// above it.
// ---
fn main() {
    let nan_first: Option<(f64, f64)> = Some((f64::NAN, 1.0));
    let above: Option<(f64, f64)> = Some((1.0, 2.0));
    println!("{} {} {} {} {} {}", nan_first < above, nan_first <= above, nan_first > above, nan_first >= above, nan_first == above, nan_first != above);
    let empty: Option<(f64, f64)> = None;
    println!("{} {} {} {} {} {}", nan_first < empty, nan_first <= empty, nan_first > empty, nan_first >= empty, nan_first == empty, nan_first != empty);
    println!("{} {} {} {} {} {}", empty < nan_first, empty <= nan_first, empty > nan_first, empty >= nan_first, empty == nan_first, empty != nan_first);
}
