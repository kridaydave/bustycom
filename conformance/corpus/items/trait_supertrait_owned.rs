// kind = "pass"
// stdout = "a-b\n^c-d 4\n"
// exit = 0
// ---
// heck's public API: `pub trait ToKebabCase: ToOwned { fn to_kebab_case(&self) ->
// Self::Owned; }`, implemented for `str`, so one method answers a `String`
// through an associated type the *supertrait* declares. The call site holds a
// `&str`, and the answer is bound by annotation to `String`, which is how
// `Self::Owned` is read at a call.
use std::borrow::ToOwned;

trait ToDashed: ToOwned {
    fn to_dashed(&self) -> Self::Owned;
}

impl ToDashed for str {
    fn to_dashed(&self) -> String {
        let mut out = String::new();
        for c in self.chars() {
            if c == '_' {
                out.push('-');
            } else {
                out.push(c);
            }
        }
        out
    }
}

fn main() {
    let s: &str = "a_b";
    println!("{}", s.to_dashed());
    let owned_out: String = "^c_d".to_dashed();
    println!("{} {}", owned_out, owned_out.len());
}
