// `impl Deref` with `type Target = str`: the one place `str` names a type without
// a `&` in front of it, because `Deref::Target` is `?Sized` in rustc. The block's
// own binding answers `Self::Target` in the signature, and the `deref` call hands
// back the string view.

use core::ops::Deref;

struct Name {
    text: [u8; 2],
}

impl Name {
    fn view(&self) -> &str {
        "ok"
    }
}

impl Deref for Name {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.view()
    }
}

struct Tag {
    mark: i64,
}

impl Tag {
    fn view(&self) -> &str {
        "tagged"
    }
}

impl Deref for Tag {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.view()
    }
}

fn length(s: &str) -> usize {
    s.len()
}

fn main() {
    let n = Name { text: [1, 2] };
    let s: &str = n.deref();
    println!("{}", s.len());
    let t = Tag { mark: 4 };
    println!("{}", length(t.deref()));
    println!("{}", t.mark);
}
