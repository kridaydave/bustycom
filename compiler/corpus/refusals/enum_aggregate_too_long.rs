// An enum's payloads sum: the type is a tag beside every variant's fields, so a
// variant of 40000 and another of 40000 are 80000 elements laid out.
enum Either {
    Left([i8; 40000]),
    Right([i8; 40000]),
}

fn take(_e: Either) -> i64 {
    1
}

fn main() {
    println!("{}", 2);
}
