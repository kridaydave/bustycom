// kind = "pass"
// stdout = "3 7 5\n"
// exit = 0
//
// `Option<K>` where `K` is the enclosing item's own parameter: the payload slot
// holds the parameter and the instantiation substitutes the argument, the same rule
// a vector's element follows. Four positions are here because they are four
// different readers of the same type — a parameter, a return, a `match` on a
// generic value, and a struct field whose layout is only known once `K` is.
//
// `nest` is the refusal this does not open: an option whose payload is another
// option still has no element row, and `items/option_impl_of_a_parameter_refused.rs`
// pins the other half (an impl of the option itself).
// ---
struct Holder<K> {
    v: Option<K>,
}

fn get<K>(h: Holder<K>) -> Option<K> {
    h.v
}

fn pick<K: Copy>(o: Option<K>) -> Option<K> {
    match o {
        Some(v) => Some(v),
        None => None,
    }
}

trait Sink {
    fn take<K>(&mut self, o: Option<K>) -> i64;
}

struct S;

impl Sink for S {
    fn take<K>(&mut self, o: Option<K>) -> i64 {
        match o {
            Some(_) => 1,
            None => 0,
        }
    }
}

fn main() {
    let h = Holder { v: Some(7i64) };
    let picked = pick(Some(5i64));
    let got = match get(h) {
        Some(n) => n,
        None => 0,
    };
    let mut s = S;
    let _ = s.take::<i64>(None);
    println!("{} {} {}", match Some(3i64) { Some(n) => n, None => 0 }, got, match picked { Some(n) => n, None => 0 });
}
