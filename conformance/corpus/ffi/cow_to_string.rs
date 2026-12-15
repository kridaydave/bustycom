// kind = "pass"
// stdout = "owned borrowed len=5 8\npath=/a/b.rs\n"
// exit = 0
//
// `Cow<str>::to_string` — the program the `Display` impl actually adds.
//
// The *bound* `Cow<str>: Display` was already settled elsewhere (a `display_bound`
// special case answers a generic bound without an impl row), so a case that only
// asks the bound passes on both sides of an impl and pins nothing. What does not
// answer without one is `ToString`'s blanket: `to_string` is `E0599` on a `Cow`
// with no `Display` impl, and printing, len and the lossy half are here so the
// text each half writes is compared and not just the call's success.
// ---
use std::borrow::Cow;
use std::path::Path;

fn main() {
    let owned: Cow<'_, str> = Cow::Owned(String::from("owned"));
    let borrowed: Cow<'_, str> = Cow::Borrowed("borrowed");
    println!("{} {} len={} {}", owned.to_string(), borrowed.to_string(), owned.to_string().len(), borrowed.to_string().len());

    let path = Path::new("/a/b.rs");
    let lossy = path.to_string_lossy();
    println!("path={}", lossy.to_string());
}
