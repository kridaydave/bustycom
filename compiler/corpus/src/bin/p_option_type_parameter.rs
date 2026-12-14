// `Option<T>` where `T` is the enclosing item's own parameter: the payload slot
// holds the parameter and the instantiation substitutes the argument, the same rule
// a vector's element follows. This used to refuse (BUSTY002, "an `Option` of
// `{type parameter}`"), when `option_payload` declined a payload that was not yet a
// number, a bool, a struct or an enum; the representation already spelled it for the
// prelude's own `impl<T> Option<T>`, so the case is a program whose output the
// differential test pins against rustc.
//
// The positions are four readers of the same type: a parameter, a return, a struct
// field whose layout is only known once `T` is, and a generic trait method. An
// option whose payload is *another* option still has no element row and is still
// refused — this program does not spell one.
struct Holder<T> {
    v: Option<T>,
}

fn wrap<T: Copy>(value: T) -> Option<T> {
    Some(value)
}

fn unwrap_or_zero<T: Copy>(o: Option<T>) -> T {
    match o {
        Some(v) => v,
        None => panic!("absent"),
    }
}

trait Sink {
    fn depth<T>(&mut self, o: Option<T>) -> i64;
}

struct Counting;

impl Sink for Counting {
    fn depth<T>(&mut self, o: Option<T>) -> i64 {
        match o {
            Some(_) => 1,
            None => 0,
        }
    }
}

fn main() {
    println!("{}", wrap(3u8).unwrap());
    let h = Holder { v: Some(7i64) };
    println!("{}", unwrap_or_zero(h.v));
    let mut c = Counting;
    println!("{} {}", c.depth(Some(1u8)), c.depth::<u8>(None));
    let absent: Option<i64> = None;
    println!("{}", c.depth(absent));
}
