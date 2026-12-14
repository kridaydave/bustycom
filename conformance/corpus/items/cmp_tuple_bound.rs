// kind = "pass"
// stdout = "1 3 1\ntrue false\ntrue false\n1 3\na true\ntrue\n"
// exit = 0
//
// A tuple implements the comparison traits its elements do — rustc's builtin
// impls are elementwise, so `(A, B): Ord` holds exactly when `A: Ord` and `B: Ord`
// — and the *bound* is what makes `fn pick<T: Ord>(a: T, b: T)` callable at a
// tuple. The operator already lowered; without the bound the call was
// `E0277: the trait bound `{tuple}: Ord` is not satisfied`, which is why this case
// instantiates the same generic function at a pair, a nested pair, a `(char,
// bool)` and an `Ordering` rather than comparing tuples directly.
//
// `Eq` is the same question one trait over, and `PartialEq`/`PartialOrd` are the
// two an ordering operator needs; all three are here so a bound that answered only
// `Ord` cannot pass. The last two lines are the shapes an enumeration of element
// types would miss: a tuple whose second element is itself a tuple, and one whose
// elements are not scalars this build compares by instruction.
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
    let pair = pick(('a', true), ('b', false));
    println!("{} {}", pair.0, pair.1);
    let order = pick(Ordering::Greater, Ordering::Less);
    println!("{}", order == Ordering::Less);
}
