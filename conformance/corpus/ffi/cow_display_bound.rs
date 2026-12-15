// kind = "pass"
// stdout = "bound=<borrowed> bound=<owned>\nlossy=<dir/file name>\nview=<text>\n"
// exit = 0
//
// `Cow<str>: Display` as a *bound* — the shape clap_lex's own source needs at
// `src/lib.rs:392`, `pub fn display(&self) -> impl std::fmt::Display + 's`.
//
// `println!("{}", cow)` never reached this: the format builder carries a `Cow`
// argument through its own view, so it printed correctly while the trait was
// still missing from the impl table. A generic function whose bound *is*
// `Display` is what asks the table, and it refused with E0277 on a program
// rustc accepts. Both the `impl Trait` return and the explicit bound are here
// because they are two sites of the one bound.
// ---
use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::fmt::Display;

fn wrap<T: Display>(value: T) -> String {
    format!("<{}>", value)
}

fn view(text: &str) -> impl Display + '_ {
    Cow::Borrowed(text)
}

fn lossy(inner: &OsStr) -> impl Display + '_ {
    inner.to_string_lossy()
}

fn main() {
    let borrowed: Cow<'_, str> = Cow::Borrowed("borrowed");
    let owned: Cow<'_, str> = Cow::Owned(String::from("owned"));
    println!("bound={} bound={}", wrap(borrowed), wrap(owned));

    let name = OsString::from("dir/file name");
    println!("lossy={}", lossy(&name));

    println!("view={}", view("text"));
}
