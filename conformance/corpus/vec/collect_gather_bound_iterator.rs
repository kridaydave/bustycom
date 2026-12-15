// kind = "pass"
// stdout = "nested=2 first=2 second=3\nagain=1 2\nstrings=2 longest=three\n"
// exit = 0
//
// A gather whose item only the position names, applied to an iterator value
// **bound to a name** — clap_lex's `impl<I, T> From<I> for RawArgs` body,
// `val.map(|x| x.into()).collect()`.
//
// An iterator bound to a name is materialised where it is bound, so the
// `.collect()` above it is a consumer over a `Vec` *value*. That arm used to take
// the element from `item_of`, which answers `&T` for an element that owns a
// buffer, and the annotation then read `expected Vec<OsString>, found
// Vec<&OsString>`. Taking the sequence's own element instead is right and not
// enough: a loop that reads each element out of a slot the source still releases
// is two owners of one buffer (`free(): double free detected in tcache 2` under
// valgrind). The answer is the sequence itself, handed on moved — what rustc's
// `IntoIterator for Vec<T>` does — so there is one owner, no loop and no copy.
// ---
use std::ffi::OsString;

fn gather<S: Into<OsString>>(iter: impl IntoIterator<Item = S>) -> Vec<OsString> {
    let it = iter.into_iter();
    let items: Vec<OsString> = it.map(|x| x.into()).collect();
    items
}

fn main() {
    let items = gather(["ab", "cde"]);
    println!("nested={} first={} second={}", items.len(), items[0].len(), items[1].len());

    let again = gather(["xy"]);
    println!("again={} {}", again.len(), again[0].len());

    let words = vec!["one", "three"];
    let owned: Vec<String> = words.iter().map(|w| String::from(*w)).collect();
    let mut longest = "";
    for word in &owned {
        if word.len() > longest.len() {
            longest = word.as_str();
        }
    }
    println!("strings={} longest={}", owned.len(), longest);
}
