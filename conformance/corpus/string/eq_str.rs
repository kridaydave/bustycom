// kind = "pass"
// stdout = "eq both ways\nne one way\nequal strings\ndifferent strings differ\n"
// exit = 0
//
// A `String` compared with a `&str`, in both directions, and with another `String`:
// rustc's `PartialEq<str> for String`, `PartialEq<&str> for String` and
// `PartialEq for String`, which are the comparisons a crate's documentation writes
// as `assert_eq!(value.to_string(), "expected")` and the ones a doc test reaches
// first. Every one of them answered `BUSTY002: a comparison between `String` and
// `&str` (this build has no `PartialEq` for String)` before this case existed.
//
// The answer is the two byte runs compared, which is what the `&str` comparisons
// beside them already do: the same bytes in the same order are equal, a different
// byte is not, and the side the operator was written on does not matter. The last
// line is the one that keeps an always-equal comparison out: two `String`s of
// different lengths are not equal.
// ---
fn main() {
    let text = String::from("ab");

    if text == "ab" && "ab" == text {
        println!("eq both ways");
    }
    if text != "cd" && "cd" != text {
        println!("ne one way");
    }

    let other = String::from("ab");
    if text == other {
        println!("equal strings");
    }

    let longer = String::from("abc");
    if longer != other {
        println!("different strings differ");
    }
    if longer == other {
        println!("wrong");
    }
}
