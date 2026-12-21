// kind = "pass"
// stdout = "Some(5)\nNone\nside(1)\nNone\nside(2)\nSome(2)\n7\nSome(3)\ndrop gone\ntrue\ndrop-kept\ndrop drop-kept\nSome(7)\nSome(\"hi\")\n0\n2\n"
// exit = 0
//
// `bool::then_some` — clap_builder's `ValueRange::num_values`, which is
// `self.is_fixed().then_some(self.start_inclusive)` (`src/builder/range.rs:116`).
// rustc's `impl bool { pub fn then_some<T>(self, t: T) -> Option<T> }` answers
// `Some(t)` where the condition holds and `None` otherwise, taking `t` by value.
//
// `t` is an *argument* and therefore a value taken at the call whether or not the
// condition holds: `side(1)`/`side(2)` print on both paths, which is the whole
// difference from `then`'s closure. A lowering that built the payload only on the
// `true` arm would print one `side` line fewer and this case pins both.
//
// The payload's type is the argument's own — `Some(2)` is the `u32` `side` answered,
// not the fallback integer — and where the answer is written down (`let v: Option<u8> =
// …then_some(7)`) the argument reads as that element.
//
// A reference payload is the niche'd `Option<&T>` (`Some(7)`, `Some(hi)`), and the
// answer chains like any other option — `unwrap_or` on a `None`, `unwrap` over a
// nested `Option`.
//
// The two `drop` lines are the owning payloads: `then_some(Noisy)` frees its value
// on both paths, once each — a lowering that built it on the `false` arm and forgot
// it would print no `drop gone` and leak the buffer.
// ---
struct Noisy(&'static str);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn side(n: u32) -> u32 {
    println!("side({n})");
    n
}

fn main() {
    let yes = true;
    let no = false;

    println!("{:?}", yes.then_some(5u8));
    println!("{:?}", no.then_some(5u8));

    // Taken at the call: the receiver is read first, then the argument, and the
    // argument's side effect happens whichever way the condition goes.
    let a = no.then_some(side(1));
    println!("{:?}", a);
    let b = yes.then_some(side(2));
    println!("{:?}", b);

    // The written element types the argument.
    let v: Option<u8> = yes.then_some(7);
    println!("{}", v.unwrap());

    // clap's own line: a `usize` payload behind a condition.
    let start = 3usize;
    let fixed = start == 3usize;
    println!("{:?}", fixed.then_some(start));

    // An owning payload is released on both paths, once each.
    let owned = no.then_some(Noisy("gone"));
    println!("{}", owned.is_none());
    let kept = yes.then_some(Noisy("drop-kept"));
    println!("{}", kept.unwrap().0);

    // A reference payload is the niche'd `Option<&T>`, and the answer chains.
    let x = 7u8;
    let r: Option<&u8> = yes.then_some(&x);
    println!("{:?}", r);
    println!("{:?}", yes.then_some("hi"));
    println!("{}", no.then_some(5).unwrap_or(0));
    println!("{}", yes.then_some(Some(2)).unwrap().unwrap());
}
