// kind = "pass"
// stdout = "7 kept\n5\nz 1\n8 deep\nmid\n100 2\n"
// exit = 0
//
// A field rustc reaches by **autoderef**: the wrapper's own type does not declare
// it and a type its user `Deref` chain reaches does. Three wrappers, because the
// step is per level and not one shape — `ManuallyDrop`'s, whose payload is the
// field, a newtype's `Target = S`, and a chain two deep, which is two `deref`
// calls and the place the second one names.
//
// The order is rustc's: an impl's own field shadows anything behind it, and only a
// name it does not declare is looked for down the chain — `own.x` reads `Own`'s
// field while `own.tail` reads `S`'s. `&held.name` is the address of the field
// *inside* the target, which is the shape proc-macro2's `take_inner` writes as
// `ptr::read(&nodrop.inner)`; it is a borrow and not a copy, so a payload that
// owns its text is never given two owners.
//
// The chain's own levels own text, so a step that read the target *by value*
// rather than through the reference the `deref` call hands back would copy it —
// and print the same answer before freeing one buffer twice.
// ---
use std::mem::ManuallyDrop;

struct S {
    x: i64,
    name: String,
    tail: i64,
}

struct W(S);

impl std::ops::Deref for W {
    type Target = S;
    fn deref(&self) -> &S {
        &self.0
    }
}

struct Inner {
    n: i64,
    text: String,
}

struct Middle {
    inner: Inner,
    tag: String,
}

struct Outer(Middle);

impl std::ops::Deref for Middle {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.inner
    }
}

impl std::ops::Deref for Outer {
    type Target = Middle;
    fn deref(&self) -> &Middle {
        &self.0
    }
}

struct Own {
    x: i64,
    inner: S,
}

impl std::ops::Deref for Own {
    type Target = S;
    fn deref(&self) -> &S {
        &self.inner
    }
}

fn main() {
    let held = ManuallyDrop::new(S { x: 7, name: String::from("kept"), tail: 9 });
    println!("{} {}", held.x, &held.name);

    let w = W(S { x: 5, name: String::from("z"), tail: 1 });
    println!("{}", w.x);
    let r = &w.name;
    println!("{} {}", r, w.tail);

    let o = Outer(Middle { inner: Inner { n: 8, text: String::from("deep") }, tag: String::from("mid") });
    println!("{} {}", o.n, &o.text);
    let g = &o.tag;
    println!("{}", g);

    let own = Own { x: 100, inner: S { x: 1, name: String::from("behind"), tail: 2 } };
    println!("{} {}", own.x, own.tail);
}
