// kind = "pass"
// stdout = "8 2 4 8\ntrue true true true\n"
// exit = 0
//
// The prelude's free functions resolve unqualified in rustc — `drop`, `size_of`,
// `size_of_val`, `align_of`, `align_of_val` and nothing else — and each of the
// four that answers a number must answer the same number as its `std::mem` path.
// The first line is the numbers, the second is the two spellings agreeing, so a
// build that resolved the bare name to a different function would print a
// different answer or fail to link.
// ---
struct Aligned {
    small: u8,
    word: u64,
}

fn main() {
    let x = 1u32;
    let a = Aligned { small: 1, word: 2 };
    println!("{} {} {} {}", size_of::<u64>(), align_of::<u16>(), size_of_val(&x), align_of_val(&a));
    println!(
        "{} {} {} {}",
        size_of::<u64>() == std::mem::size_of::<u64>(),
        align_of::<u16>() == std::mem::align_of::<u16>(),
        size_of_val(&x) == std::mem::size_of_val(&x),
        align_of_val(&a) == std::mem::align_of_val(&a)
    );
}
