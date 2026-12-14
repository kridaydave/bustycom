// kind = "pass"
// stdout = "2\n3\n4\n2 3\n1\n9\n5\n"
// exit = 0
//
// Three `next()`s over a vector of an owning struct: each answer is the element
// that was there, and each call shifts the rest down, so a value read after the
// shift has to be the one the call took rather than the bytes it left behind.
// Two answers held at once cover the case where the second shift runs while the
// first element is still alive — the first must not be what the shift moved. The
// last two lines are the loop spellings, which never reach the take-from-front
// step and must keep walking the same elements.
// ---
use std::ffi::OsString;

fn main() {
    let v: Vec<OsString> = vec![OsString::from("ab"), OsString::from("cde"), OsString::from("fghi")];
    let mut it = v.into_iter();
    println!("{}", it.next().unwrap().len());
    println!("{}", it.next().unwrap().len());
    println!("{}", it.next().unwrap().len());

    let held: Vec<OsString> = vec![OsString::from("ab"), OsString::from("cde"), OsString::from("fghi")];
    let mut hit = held.into_iter();
    let first = hit.next().unwrap();
    let second = hit.next().unwrap();
    println!("{} {}", first.len(), second.len());
    println!("{}", hit.len());

    let whole: Vec<OsString> = vec![OsString::from("ab"), OsString::from("cde"), OsString::from("fghi")];
    let mut n = 0;
    for x in whole {
        n += x.len();
    }
    println!("{}", n);

    let bound: Vec<OsString> = vec![OsString::from("ab"), OsString::from("cde")];
    let iter = bound.into_iter();
    let mut m = 0;
    for x in iter {
        m += x.len();
    }
    println!("{}", m);
}
