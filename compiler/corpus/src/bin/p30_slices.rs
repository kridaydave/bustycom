// Slices: a `&[T]` parameter, a `&mut [T]` parameter read through, `&arr` and
// `&mut arr` coercing to a slice, subslices taken with `a..b`, `a..=b`, `..b` and
// `a..`, and `for` over a range and over a slice — including `continue` and
// `break`, which must reach the counter's step.
fn sum(s: &[i32]) -> i32 {
    let mut total = 0;
    for x in s {
        total = total + x;
    }
    total
}

fn count_above(s: &[i32], limit: i32) -> i32 {
    let mut n = 0;
    let mut i = 0;
    while i < 3 {
        if s[i] > limit {
            n = n + 1;
        }
        i = i + 1;
    }
    n
}

fn last_of(s: &mut [i32]) -> i32 {
    s[2]
}

fn fill(s: &mut [i32], value: i32) {
    let mut i = 0;
    while i < s.len() {
        s[i] = value + 1;
        i = i + 1;
    }
}

fn id<T>(x: T) -> T {
    x
}

fn main() {
    let a = [3, 1, 4, 1, 5];
    println!("{}", a.len());
    let borrowed = &a;
    println!("{}", borrowed.len());
    let mut counted = 0;
    let mut k = 0;
    while k < a.len() {
        counted = counted + borrowed[k];
        k = k + 1;
    }
    println!("{}", counted);
    println!("{}", sum(&a));
    println!("{}", count_above(&a, 2));

    let mut b = [0; 3];
    b[0] = 9;
    b[1] = 8;
    b[2] = 7;
    println!("{}", last_of(&mut b));
    println!("{}", sum(&b));

    let head = &a[..2];
    println!("{}", sum(head));
    let tail = &a[2..];
    println!("{}", sum(tail));
    let middle = &a[1..3];
    println!("{}", sum(middle));
    let closed = &a[0..=1];
    println!("{}", sum(closed));
    let whole = &a[..];
    println!("{}", whole[4]);

    // `continue` skips the rest of the body but the counter still steps, and
    // `break` leaves from the middle of a range.
    let mut evens = 0;
    for i in 0..5 {
        if i == 3 {
            continue;
        }
        if i == 4 {
            break;
        }
        evens = evens + i;
    }
    println!("{}", evens);

    let mut running = 0;
    for x in tail {
        if running > 3 {
            break;
        }
        running = running + x;
    }
    println!("{}", running);

    for i in 1..=3 {
        println!("{}", a[i]);
    }

    // A borrow through a generic function is a coercion site: the slice's element
    // has to survive the `T` it was passed as.
    let through = id(&a);
    println!("{}", through.len());
    println!("{}", through[3]);
    println!("{}", (&a[1..3]).len());
    let piece = id(&a[1..3]);
    println!("{}", piece.len());
    println!("{}", sum(piece));

    // `&mut [T]` narrows to `&[T]` where a shared slice is wanted.
    let mut owned = [6, 7];
    println!("{}", sum(&mut owned));

    // An inclusive range that ends at its type's maximum: stepping past the end
    // would wrap, so the loop stops at the end instead of counting on.
    let mut small = 0;
    for i in 250u8..=255u8 {
        small = small + 1;
    }
    println!("{}", small);

    // A write to the loop variable is a write to a copy of this turn's value, as
    // rustc's is: it does not steer the loop.
    for mut i in 0..3 {
        println!("{}", i);
        i = 100;
    }
}
