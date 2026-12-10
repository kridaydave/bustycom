// Compound assignment: all ten operators on one place, a field of a struct, an
// index of an array at a constant, and an index at a name. Each is `a op= b`,
// which is `a = a op b` where the place may be read twice; a place that may not
// (`arr[index_of()] += 1`) is refused by name rather than evaluated twice.
struct Pair {
    left: u64,
    right: u64,
}

fn main() {
    let mut n = 10u64;
    n += 5;
    n -= 3;
    n *= 2;
    n /= 4;
    n %= 5;
    n ^= 3;
    n &= 6;
    n |= 1;
    n <<= 2;
    n >>= 1;
    println!("{}", n);

    let mut pair = Pair { left: 4, right: 8 };
    pair.left += 1;
    pair.right ^= 3;
    pair.left *= pair.right;
    println!("{} {}", pair.left, pair.right);

    let mut slots = [1u64, 2, 3];
    slots[0] += 10;
    slots[2] ^= 7;
    println!("{} {} {}", slots[0], slots[1], slots[2]);

    let mut at = 1;
    slots[at] += 100;
    println!("{}", slots[1]);
    at += 1;
    println!("{}", at);
}
