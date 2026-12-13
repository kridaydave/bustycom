// kind = "refuse"
// code = "BUSTY002"
// phrase = "an impl's trait argument cannot be `?Sized` in this build"
// stdout = "5\n2\n"
// exit = 0
//
// `core::borrow::Borrow` stays a named refusal, and the name is *not* the wall. It
// is one trait with one method and the import is cheap to declare; what serde_json
// asks of it cannot be written here, and declaring the name would move a named
// refusal into a diagnostic about the crate's own `str`:
//
// - **`String: Borrow<str>`** is the instantiation `serde_json`'s map needs
//   (`String: Borrow<Q>` with a `?Sized` `Q`, `src/map.rs:85` and nineteen more).
//   `impl Borrow<str> for String` is `E0277`, "the size for values of type `str`
//   cannot be known at compilation time: a type argument of the trait `Borrow` in
//   an `impl` header" — `?Sized` is writable on the *trait's* parameter
//   (`trait Borrow<Borrowed: ?Sized>` registers) and not on an impl's argument, and
//   each of the twenty sites writes the bound.
// - **The blanket `impl<T> Borrow<T> for T`** registers and answers nothing: a
//   `.borrow()` on a concrete type through it is `E0599`, "no method named `borrow`
//   found for String" — the `&self` receiver on a type parameter this build refuses.
// - **`where String: Borrow<Q>`** is refused before either: a `where` clause on a
//   type that is not a parameter of the item (`BUSTY002`, named at the clause).
//
// So the honest model of `Borrow` here is the empty one, and the refusal names the
// module so a crate learns which name it is missing — and, because this name has a
// cause this build can state, it carries that cause in the diagnostic itself
// (`NOT_BUILT_REASONS` in `busty-resolve`). The `phrase` above is that clause: the
// case fails if the reason stops being said, which is what makes promotion a
// deletion rather than a discovery. The program below is the
// `pass` it becomes — same path, `kind` flipped — in the commit that lets an
// impl's trait argument be `?Sized` and a `where` clause name a concrete type; it
// compiles and prints `5`/`2` under rustc today, which is what the header records.
// ---
use core::borrow::Borrow;

fn get<Q: ?Sized>(map: &Vec<String>, key: &Q) -> usize
where
    String: Borrow<Q>,
    Q: Ord,
{
    map.len() + cell_len(map, key)
}

fn cell_len<Q: ?Sized>(map: &Vec<String>, key: &Q) -> usize
where
    String: Borrow<Q>,
    Q: Ord,
{
    let first: &String = &map[0];
    let borrowed: &Q = first.borrow();
    if borrowed == key { 1 } else { 0 }
}

fn main() {
    let mut v: Vec<String> = Vec::new();
    v.push(String::from("alpha"));
    let s = String::from("alpha");
    let short: &str = s.borrow();
    println!("{}", short.len());
    println!("{}", get(&v, "alpha"));
}
