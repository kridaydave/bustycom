// kind = "pass"
// stdout = "byte 7\nword -5\nwide 340282366920938463463374607431768211455\ntext owned\nslots 2 16 32\nbid -9\nfield 1\npick 4\nempty none\nheld 200 9\nwide held none\nword held 123456789 2\nholder slots 3 24 48\n"
// exit = 0
//
// TLDR: `Option<T>` whose `T` is the enclosing item's own parameter is the
// tag-and-payload shape with a slot the *argument* sizes, in a free function, a
// trait method, an inherent method and a struct field, and every read of it
// prints rustc's value.
//
// `option_payload` refused a bare type parameter by name — "an `Option` of
// `{type parameter}`" — because a parameter stands for an argument only an
// instantiation knows. But the element that stands for one already exists
// (`ElemTy::Param`, the element `Option<Self::Item>` uses for a projection),
// `size_of` sizes an option from its element, and `subst_ty` replaces the element
// before a body reaches MIR, so nothing downstream ever holds an open payload.
// The slot is therefore the parameter's size *at the call*: `slots` prints 2, 16
// and 32 for `u8`, `i64` and `u128`, which no template-sized 16-byte slot could
// answer, and `holder slots` prints 3, 24 and 48 for the same three widths behind
// a struct field, where the layout is the instantiation's rather than the
// template's.
//
// Four payload widths are here — the `u8` arm is two bytes and the `u128` arm is
// 32, so a fixed one-word payload truncates the wide value and over-runs the
// narrow one — beside a `String` payload (a buffer the option frees where it is
// dropped) and a `None`. serde's generated code writes this shape everywhere
// (`de/mod.rs`: `fn next_element<T>(&mut self) -> Result<Option<T>, Self::Error>`),
// so the return position is the one that matters and the parameter position
// (`bid`, `pick`) is the same predicate.
// ---
struct Wrap<T> {
    v: T,
}

struct Holder<T> {
    v: Option<T>,
    n: u8,
}

fn give<T>(x: T) -> Option<T> {
    Some(x)
}

fn slot<T>(_: &T) -> usize {
    std::mem::size_of::<Option<T>>()
}

trait Bid {
    fn ask<T>(&mut self, t: T) -> Option<T>;
}

struct Desk;

impl Bid for Desk {
    fn ask<T>(&mut self, t: T) -> Option<T> {
        Some(t)
    }
}

impl<T> Wrap<T> {
    fn pick<U>(&self, u: U) -> Option<U> {
        Some(u)
    }

    fn empty(&self) -> Option<usize> {
        None
    }
}

fn main() {
    match give(7u8) {
        Some(v) => println!("byte {}", v),
        None => println!("byte none"),
    }
    match give(-5i64) {
        Some(v) => println!("word {}", v),
        None => println!("word none"),
    }
    match give(340282366920938463463374607431768211455u128) {
        Some(v) => println!("wide {}", v),
        None => println!("wide none"),
    }
    match give(String::from("owned")) {
        Some(v) => println!("text {}", v),
        None => println!("text none"),
    }
    println!("slots {} {} {}", slot(&0u8), slot(&0i64), slot(&0u128));
    let mut desk = Desk;
    match desk.ask(-9i32) {
        Some(v) => println!("bid {}", v),
        None => println!("bid none"),
    }
    let w = Wrap { v: 1u8 };
    println!("field {}", w.v);
    match w.pick(4u16) {
        Some(v) => println!("pick {}", v),
        None => println!("pick none"),
    }
    match w.empty() {
        Some(v) => println!("empty {}", v),
        None => println!("empty none"),
    }
    let a = Holder { v: Some(200u8), n: 9 };
    match a.v {
        Some(x) => println!("held {} {}", x, a.n),
        None => println!("held none"),
    }
    let b: Holder<u128> = Holder { v: None, n: 1 };
    match b.v {
        Some(x) => println!("wide held {}", x),
        None => println!("wide held none"),
    }
    let c = Holder { v: Some(123456789i64), n: 2 };
    match c.v {
        Some(x) => println!("word held {} {}", x, c.n),
        None => println!("word held none"),
    }
    println!(
        "holder slots {} {} {}",
        std::mem::size_of::<Holder<u8>>(),
        std::mem::size_of::<Holder<i64>>(),
        std::mem::size_of::<Holder<u128>>()
    );
}
