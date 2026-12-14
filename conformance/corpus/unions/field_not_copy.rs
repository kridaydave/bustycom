// kind = "error"
// code = "E0740"
//
// A union field that owns a buffer: reading it would copy a `String` out of bytes
// nobody promised the `String` was still in — two owners of one allocation — so
// rustc refuses the declaration itself with `E0740` and this build must not accept
// it. The `drop` is what makes accepting the declaration visible: the union is
// dropped at the end of `main`, and glue that ran the `String`'s release would free
// whatever those bytes happen to hold.
// ---
union Owning {
    text: String,
    number: u64,
}

fn main() {
    let u = Owning { number: 7 };
    println!("{}", unsafe { u.number });
}
