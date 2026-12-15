// kind = "pass"
// stdout = "true 4 2\ntrue true\n"
// exit = 0
//
// `#[derive(Clone)]` over a field whose element is itself a container. The walk
// refused this by name — "this build walks one container at a time" — because the
// element's own clone had no shape: the element arrives as a reference, and
// `.clone()` on one answers the reference rather than the value. The walk now
// steps into the element's shape from its pointee, which is what rustc's
// expansion does at every level.
//
// `Option<Option<String>>` is `clap_builder`'s `Arg::help_heading`, the field that
// made `clap_builder 4.6.10` stop at `arg.rs:59`. `Option<Vec<String>>` is the
// same walk with a vector's element swap, and the third line is the `None` copy,
// which must stay `None` at every depth.
// ---
#[derive(Clone)]
struct Nested {
    heading: Option<Option<String>>,
    names: Option<Vec<String>>,
}

fn main() {
    let a = Nested {
        heading: Some(Some(String::from("abcd"))),
        names: Some(vec![String::from("x"), String::from("yz")]),
    };
    let b = a.clone();
    let mut depth = 0;
    match b.heading {
        Some(inner) => {
            match inner {
                Some(text) => { depth = text.len(); }
                None => {}
            }
        }
        None => {}
    }
    let mut names = 0;
    match b.names {
        Some(list) => { names = list.len(); }
        None => {}
    }
    println!("{} {} {}", a.heading.is_some(), depth, names);
    let empty = Nested { heading: None, names: None };
    let copy = empty.clone();
    println!("{} {}", copy.heading.is_none(), copy.names.is_none());
}
