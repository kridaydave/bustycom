// kind = "pass"
// stdout = "7\nhi\n7\n7\n"
// exit = 0
//
// A projection over a type that holds a reference — csv 1.4.0's
// `src/byte_record.rs:88:10`. The derived `Clone` over a `Vec<u8>` field writes
// `self.fields.iter().cloned().collect()`, and reading the walk's `Item` asks an
// associated type of an instantiation holding a `&u8`; a reference to a scalar
// reads as `Ty::PrimRef`, which the settledness test had no arm for, so
// `<IntoIter<&u8> as Iterator>::Item` was refused as "of a type the instantiation
// does not settle" where rustc answers `&u8` and runs the program.
//
// The neighbours are the narrowing: a `&str`, two instantiations deep
// (`W<W<&u8>>`) and a `Vec<&u8>` element, each printing its answer. `take` reads
// the projection in argument position, which is the position the derived body
// reads its walk's item from.
// ---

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
