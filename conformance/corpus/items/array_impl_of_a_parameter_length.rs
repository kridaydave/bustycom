// kind = "pass"
// stdout = "8 5\n2 3\n5\n"
// exit = 0
//
// A trait impl whose self type is an array whose *length* is the impl's own const
// parameter: `impl<'q, T: 'q, const N: usize> Rep for [T; N]`, with a by-value
// `self` receiver — `quote`'s `RepAsIteratorExt` header. The length is written
// nowhere at the call, so the impl is settled from the receiver's own length: `N`
// is read as a value in the body, and `Self::Iter` is an associated type bound to
// `[T; N]`. Two lengths answer differently on purpose — a build that answered
// every array from the first instantiation would print `3` where `5` belongs.
// Elements are read before the receiver is consumed, so the case measures the
// header and not the order of a move.
// ---
trait Rep<'q> {
    type Iter;

    fn rep(self) -> Self::Iter;

    fn len(self) -> usize;
}

impl<'q, T: 'q, const N: usize> Rep<'q> for [T; N] {
    type Iter = [T; N];

    fn rep(self) -> [T; N] {
        self
    }

    fn len(self) -> usize {
        N
    }
}

fn main() {
    let three = [1u8, 2, 3];
    let five = [4u8, 5, 6, 7, 8];
    let tail = five[4];
    let second = five[1];
    let third = three[2];
    println!("{} {}", tail, second);
    let copied = three.rep();
    println!("{} {}", copied[1], third);
    println!("{}", five.len());
}
