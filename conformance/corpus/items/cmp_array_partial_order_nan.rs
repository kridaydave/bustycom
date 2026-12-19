// kind = "pass"
// stdout = "false false false false false true\nfalse false false false false true\nfalse false true true false true\nfalse false false false false true\ntrue true false\n"
// exit = 0
//
// An array of floats is `PartialOrd` and not `Ord`: a `NaN` at a position is
// incomparable with what sits there on the other side, so all four orders answer
// `false` — and `==` too, while `!=` answers `true`. rustc's builtin
// `PartialOrd for [A; N]` compares lexicographically *through* the elements'
// `partial_cmp`, and the answer at a `NaN` is `None`, which no comparison
// operator accepts.
//
// This build derived `>` as `!(a <= b)` and `>=` as `!(a < b)`. At a `NaN`
// position both `lt` and `eq` are false, so `a <= b` is false and its negation
// `true`: the array answered `true true` where rustc answers `false false`. The
// four operators now each ask their own question of every position.
//
// Lines one to three put the `NaN` at the first and the second position, and put
// a `NaN` on the right of a pair whose first position decides — that last line is
// the guard that `>` has not simply been answered `false` everywhere: `2.0 > 1.0`
// decides before the incomparable position is read, so `true true` there is the
// right answer. Line four compares an array holding a `NaN` with *itself*, where
// equality must stay `false` and inequality `true`.
// ---
fn main() {
    let nan_first = [f64::NAN, 1.0];
    let above = [1.0f64, 2.0];
    println!("{} {} {} {} {} {}", nan_first < above, nan_first <= above, nan_first > above, nan_first >= above, nan_first == above, nan_first != above);
    let nan_second = [1.0f64, f64::NAN];
    println!("{} {} {} {} {} {}", nan_second < above, nan_second <= above, nan_second > above, nan_second >= above, nan_second == above, nan_second != above);
    let decided = [2.0f64, 0.0];
    let nan_last = [1.0f64, f64::NAN];
    println!("{} {} {} {} {} {}", decided < nan_last, decided <= nan_last, decided > nan_last, decided >= nan_last, decided == nan_last, decided != nan_last);
    let same = [f64::NAN, 1.0];
    println!("{} {} {} {} {} {}", same < nan_first, same <= nan_first, same > nan_first, same >= nan_first, same == nan_first, same != nan_first);
    let open_low = [1.0, 2.0];
    let open_high = [3.0, 4.0];
    println!("{} {} {}", open_low < open_high, open_high > open_low, open_low == open_high);
}
