// kind = "pass"
// stdout = "false false false false false true\nfalse false false false false true\nfalse false false false false true\nfalse false true true false true\n"
// exit = 0
//
// A tuple of floats is `PartialOrd`, the same partial order an array of them is:
// a `NaN` in a field that the walk reaches makes all four orders `false`, `==`
// `false` and `!=` `true`. The `NaN` is put in the first field and in the second,
// so a walk that read the fields backwards answers something else.
//
// The third line is a *nested* tuple — the same construction one level down, which
// recurses through `element_comparison` — where `>` was `!(a <= b)` for the same
// reason. The fourth line is the guard: a first field of `2.0` against `1.0`
// decides before the `NaN` is reached, so `>` and `>=` answer `true` there and a fix
// that simply made `>` false everywhere would print `false false` on that line.
// ---
fn main() {
    let nan_first = (f64::NAN, 1.0);
    let above = (1.0f64, 2.0);
    println!("{} {} {} {} {} {}", nan_first < above, nan_first <= above, nan_first > above, nan_first >= above, nan_first == above, nan_first != above);
    let nan_second = (1.0f64, f64::NAN);
    println!("{} {} {} {} {} {}", nan_second < above, nan_second <= above, nan_second > above, nan_second >= above, nan_second == above, nan_second != above);
    let nested = ((f64::NAN, 1.0), 2.0f64);
    let nested_above = ((1.0f64, 2.0), 2.0f64);
    println!("{} {} {} {} {} {}", nested < nested_above, nested <= nested_above, nested > nested_above, nested >= nested_above, nested == nested_above, nested != nested_above);
    let decided = (2.0f64, 0.0);
    let nan_last = (1.0f64, f64::NAN);
    println!("{} {} {} {} {} {}", decided < nan_last, decided <= nan_last, decided > nan_last, decided >= nan_last, decided == nan_last, decided != nan_last);
}
