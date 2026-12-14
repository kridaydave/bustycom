// kind = "pass"
// stdout = "1 3 1\ntrue false\ntrue false\n1 3\n1\ntrue\n1 2\ntrue\na true\ntrue\n"
// exit = 0
//
// A tuple and a container implement the comparison traits their members do —
// rustc's builtin impls are elementwise — and the *bound* is what makes
// `fn pick<T: Ord>(a: T, b: T)` callable there. The operator already lowered;
// without the bound every call below was `E0277: the trait bound `{tuple}: Ord`
// is not satisfied` (and the same one line over `Option<u8>`).
//
// The instantiations cover the member lists a bound has to reach through: a pair,
// a nested pair, an `Option`, an array, a `Vec` for equality only (its *ordering*
// operator is a separate gap), a `(char, bool)` and an `Ordering`. `Eq` and
// `PartialOrd` are here beside `Ord` so a bound that answered only one of the
// three cannot pass, and the empty option is chosen so the arm takes the `none`
// branch as well as the `some`.
// ---
use core::cmp::Ordering;

fn pick<T: Ord>(a: T, b: T) -> T {
    if a < b {
        a
    } else {
        b
    }
}

fn same<T: PartialEq + Eq>(a: T, b: T) -> bool {
    a == b
}

fn ordered<T: PartialOrd>(a: T, b: T) -> bool {
    a <= b
}

fn main() {
    let low = pick((1u8, 9u8), (1u8, 3u8));
    let high = pick((2u8, 0u8), (1u8, 9u8));
    println!("{} {} {}", low.0, low.1, high.0);
    println!("{} {}", same((1u8, 2u8), (1u8, 2u8)), same((1u8, 2u8), (1u8, 3u8)));
    println!("{} {}", ordered((1u8, 2u8), (1u8, 2u8)), ordered((2u8, 0u8), (1u8, 9u8)));
    let nested = pick((1u8, (2u8, 3u8)), (1u8, (2u8, 4u8)));
    println!("{} {}", nested.0, (nested.1).1);
    let empty = pick(Some(1u8), Some(2u8));
    println!("{}", empty.unwrap());
    let absent = pick(None, Some(4u8));
    println!("{}", absent.is_none());
    let bytes = pick([1u8, 2u8], [1u8, 3u8]);
    println!("{} {}", bytes[0], bytes[1]);
    println!("{}", same(vec![1u8, 2u8], vec![1u8, 2u8]));
    let pair = pick(('a', true), ('b', false));
    println!("{} {}", pair.0, pair.1);
    let order = pick(Ordering::Greater, Ordering::Less);
    println!("{}", order == Ordering::Less);
}
