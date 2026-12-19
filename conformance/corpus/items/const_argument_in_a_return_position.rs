// kind = "pass"
// stdout = "6 3\n30 8\n"
// exit = 0
//
// A const argument on a struct *with* a field, written in a return position:
// `fn threes() -> Tally<3>` and `fn fives() -> Tally<5>`. Both instantiate one
// template at two lengths, so a build that read the argument as nothing — or that
// answered every `Tally<_>` from the first instantiation it laid out — totals the
// wrong array. The lengths are visible in the sum (6 is 1+2+3, 30 is 4+…+8) and in
// the last element, which only the five-slot instantiation has.
// ---
struct Tally<const N: usize> {
    slots: [u64; N],
}

fn threes() -> Tally<3> {
    Tally { slots: [1, 2, 3] }
}

fn fives() -> Tally<5> {
    Tally { slots: [4, 5, 6, 7, 8] }
}

fn total<const N: usize>(t: &Tally<N>) -> u64 {
    let mut sum = 0u64;
    let mut i = 0;
    while i < N {
        sum += t.slots[i];
        i += 1;
    }
    sum
}

fn main() {
    let a = threes();
    let b = fives();
    println!("{} {}", total(&a), a.slots[2]);
    println!("{} {}", total(&b), b.slots[4]);
}
