// kind = "error"
// code = "E0277"
//
// A `String` compared with a borrow of another `String`: rustc has
// `PartialEq<str> for String`, `PartialEq<&str> for String`, `PartialEq<String>
// for str` and `PartialEq for String`, and no impl naming a reference to a
// `String`, so rustc says `can't compare String with &String` here.
//
// The reference is written inline rather than through a `let`, because the two
// spellings part company in this build: a declared `&String` keeps its type, and
// an inline `&other` reads as the `&str` view a `String` hands out, which is the
// type a `&str` operand has. A build that compared that view with the `String`
// beside it answered `true` on a program rustc rejects.
// ---
fn main() {
    let text = String::from("ab");
    let other = String::from("ab");
    if text == &other {
        println!("same");
    }
}
