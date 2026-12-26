// kind = "pass"
// stdout = "1 2\n"
// exit = 0
//
// A type named in a bound 450 lines above the enum it names: syn's
// punctuated.rs writes `Pair<T, P>` in a where bound before `enum Pair` is
// declared, and pass 2 read the declaration before its parameter row existed,
// so `Pair<T, P>` was `E0107 expected 0, found 2`. The arity is the list the
// declaration wrote.
// ---
trait Feed {
    type Item;
}

fn count<I>(_it: I) -> usize
where
    I: Feed<Item = Pair<u8, u16>>,
{
    1
}

enum Pair<T, P> {
    Both(T, P),
    Neither,
}

fn main() {
    let x: Pair<u8, u16> = Pair::Both(1, 2);
    match x {
        Pair::Both(a, b) => println!("{} {}", a, b),
        Pair::Neither => {}
    }
}
