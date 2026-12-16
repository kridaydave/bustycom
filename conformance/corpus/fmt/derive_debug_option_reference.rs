// kind = "pass"
// stdout = "Holder { opt: Some(S { n: 7 }) }\nHolder { opt: None }\nSome(3)\n"
// exit = 0
//
// A `#[derive(Debug)]` over a field whose type is `Option<&'a S>` — the shape
// `clap_lex 1.1.2`'s `ShortFlags` carries at `src/lib.rs:402` with
// `Option<&'s OsStr>`, and the one that stopped the crate at
// `busty_codegen::place_address`.
//
// The derive's expansion borrows the field before matching it
// (`let r = &self.opt; match r { Some(item) => …, None => … }`), and the payload
// read through that borrow is a *place* walk — `[Deref, Field(1)]` over the
// `&Option<&S>` the borrow is — not an `OptionPayload` rvalue. The last step
// landed a `Ty::OptRef`, which the field projection knew only as `Ty::Option` and
// `Ty::Adt`, so the walk fell through to the backend's own invariant and the whole
// crate failed as `BUSTY001`. The reference spelling is the null niche: the option
// *is* the pointer word, so member one is the place's own address; a raw pointer's
// null is a value and keeps its tag in member zero.
//
// The last line is the derive's sibling shape from the other side — an `Option<&u32>`
// built by `slice::get`, formatted directly rather than through a derive — so the
// case pins the reference payload printing the same answer both ways.
// ---
#[derive(Debug)]
struct S {
    n: u32,
}

#[derive(Debug)]
struct Holder<'s> {
    opt: Option<&'s S>,
}

fn main() {
    let s = S { n: 7 };
    let h = Holder { opt: Some(&s) };
    println!("{:?}", h);
    let none = Holder { opt: None };
    println!("{:?}", none);
    let v = [3u32];
    println!("{:?}", v.get(0));
}
