// kind = "pass"
// stdout = "(\"q\", 1)\nmake 2\nmake 3\n(2, 3)\n(\"q\", \"r\")\n([1, 2], 3)\n((\"a\", 4), 5)\n(1, \"z\")\n(P { s: \"p\" }, 6)\nafter\n"
// exit = 0
//
// `{:?}` of a tuple this statement built, whose fields own a buffer. The tuple is
// one part per element, and each part reads the tuple: bound to a place first, the
// reads borrow and the one temporary is released once, where rustc releases it.
// Re-lowered per element, the constructor ran once per field — `make 2` and `make 3`
// twice — and an owning field was freed by both the copy the read made and the
// temporary it came from, so the line printed and the program aborted with `free():
// double free detected in tcache 2`. **An argument is evaluated once, into one
// place, and the printer borrows it.**
// ---
#[derive(Debug)]
struct P {
    s: String,
}

fn make(n: i64) -> i64 {
    println!("make {}", n);
    n
}

fn main() {
    println!("{:?}", (String::from("q"), 1i64));
    println!("{:?}", (make(2), make(3)));
    println!("{:?}", (String::from("q"), String::from("r")));
    println!("{:?}", (vec![1i64, 2], 3i64));
    println!("{:?}", ((String::from("a"), 4i64), 5i64));
    println!("{:?}", (1i64, String::from("z")));
    println!("{:?}", (P { s: String::from("p") }, 6i64));
    println!("after");
}
