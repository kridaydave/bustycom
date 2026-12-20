// A projection over a type that holds a reference — csv 1.4.0's
// `src/byte_record.rs:88:10`, the wall its derived `Clone` met. A derived `Clone`
// over a `Vec<u8>` field writes `self.fields.iter().cloned().collect()`, and
// reading the walk's `Item` asks a projection of an instantiation holding a
// `&u8` — a `PrimRef`. That shape read as *unsettled*, so `<IntoIter<&u8> as
// Iterator>::Item` was `BUSTY002` where rustc answers `&u8` and runs the program.
//
// The neighbours are here because the narrowing is what could go wrong: the same
// projection at a `&str`, through two instantiations (`W<W<&u8>>`), and over a
// `Vec<&u8>` element each print their answer rather than merely compiling, so a
// fix that settled one spelling and not the others is visible in the bytes.
// `take` reads the projection in *argument* position, which is the position the
// derived body reads it from.

struct W<T>(T);

trait Has {
    type Out;
}

impl<T> Has for W<T> {
    type Out = T;
}

fn take(_: <W<&u8> as Has>::Out) {}

fn main() {
    let seven: u8 = 7;
    let r: &u8 = &seven;
    let w: W<&u8> = W(r);
    let x: <W<&u8> as Has>::Out = w.0;
    take(x);
    println!("{}", x);

    let text: &str = "hi";
    let t: <W<&str> as Has>::Out = text;
    println!("{}", t);

    let deep: W<W<&u8>> = W(W(&seven));
    let y: <W<&u8> as Has>::Out = (deep.0).0;
    println!("{}", y);

    let v = vec![&seven];
    let first: <W<&u8> as Has>::Out = v[0];
    println!("{}", first);
}
