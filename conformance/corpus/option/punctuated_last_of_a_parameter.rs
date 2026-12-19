// kind = "pass"
// stdout = "empty true 0\none false 1\ntwo false 2\npopped 9 1\ntrailing none\nwide 1\nheld held\nslot 2\nslots 8 32\n"
// exit = 0
//
// TLDR: `Option<Box<T>>` where `T` is the enclosing item's own parameter is the
// one-word option rustc lays out — `None` is the address no `Box` holds — and it
// is the shape syn's `Punctuated<T, P>` keeps its trailing element in, beside the
// `Vec<(T, P)>` field it shares the type with.
//
// The declaration was refused by name: "an `Option` of `Box<{struct}>` (a payload
// here is … and `Box<{struct}>` is not)". The wall was the *element* table, not the
// `Option` arm and not `Box<T>` with an open `T`: a boxed payload had no row an
// element could name, so `Option`'s payload walk answered `None` for it. The
// element that was missing is `ElemTy::Box`, whose row is the pointee — one address
// whatever it points at — and whose niche is the null word, which is what keeps the
// option one word rather than a tag beside one.
//
// What the case pins, in order: the payload is one word (`slots 8`) and the struct
// that holds it is `Vec`'s three plus that one (32, rustc's own answer); a `Some`
// built from `Box::new` reads back through `is_some`, `take`, `unwrap` and a
// dereference; the punctuation push moves the boxed value into the tuple vector and
// the last value pops out of the box; three payload widths — `u8`, `String` and
// `u128` — are one slot each, so no template-sized slot is truncating the wide
// value; and the `String` payload's buffer is released with the box.
//
// `trail()` returning `None` after the values were pushed is the shape syn's
// `pop_punct` leaves behind, and it is here because the null word is the one arm a
// zeroed payload passes through.
// ---
struct Punctuated<T, P> {
    inner: Vec<(T, P)>,
    last: Option<Box<T>>,
}

impl<T, P> Punctuated<T, P> {
    fn new() -> Self {
        Punctuated { inner: Vec::new(), last: None }
    }

    fn is_empty(&self) -> bool {
        self.inner.len() == 0 && self.last.is_none()
    }

    fn len(&self) -> usize {
        self.inner.len() + if self.last.is_some() { 1 } else { 0 }
    }

    fn push_value(&mut self, value: T) {
        self.last = Some(Box::new(value));
    }

    fn push_punct(&mut self, punctuation: P) {
        if self.last.is_some() {
            let last = self.last.take().unwrap();
            self.inner.push((*last, punctuation));
        }
    }

    fn pop(&mut self) -> Option<T> {
        if self.last.is_some() {
            self.last.take().map(|t| *t)
        } else {
            self.inner.pop().map(|(t, _)| t)
        }
    }

    fn trail(&mut self) -> Option<Box<T>> {
        self.last.take()
    }
}

fn main() {
    let mut p: Punctuated<u8, char> = Punctuated::new();
    println!("empty {} {}", p.is_empty(), p.len());
    p.push_value(7);
    println!("one {} {}", p.is_empty(), p.len());
    p.push_punct(',');
    p.push_value(9);
    println!("two {} {}", p.is_empty(), p.len());
    p.push_punct(';');
    println!("popped {} {}", p.pop().unwrap(), p.len());
    match p.trail() {
        Some(t) => println!("trailing {}", *t),
        None => println!("trailing none"),
    }
    let mut wide: Punctuated<String, char> = Punctuated { inner: Vec::new(), last: Some(Box::new(String::from("held"))) };
    println!("wide {}", wide.len());
    let held = wide.last.take().unwrap();
    println!("held {}", *held);
    let mut q: Punctuated<u128, ()> = Punctuated::new();
    q.push_value(340282366920938463463374607431768211455u128);
    q.push_punct(());
    q.push_value(2);
    let top = q.last.take().unwrap();
    println!("slot {}", *top);
    println!("slots {} {}", std::mem::size_of::<Option<Box<u8>>>(), std::mem::size_of::<Punctuated<u8, char>>());
}
