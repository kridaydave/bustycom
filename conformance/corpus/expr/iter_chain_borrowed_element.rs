// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// A chain over a borrowed vector whose element owns a buffer — clap's
// `args.iter().filter(|a| a.required).count()` and every builder that counts what it
// kept. rustc prints `1`, and so does this build: `iter()` over a borrowed sequence
// hands `&T` for every element (`expr/iter_item_reference.rs`), and for an element
// that owns a buffer the address is also the only item a value model could give —
// a copy of it would be a second owner of the buffer the vector still frees. The
// same chain over `i64` elements is the shape `iter_chain_methods.rs` passes, and
// reading one element by hand (`args[0].id.len()`) is accepted.
struct Arg {
    id: String,
    required: bool,
}

fn main() {
    let args = vec![
        Arg { id: String::from("input"), required: true },
        Arg { id: String::from("output"), required: false },
    ];
    let required = args.iter().filter(|a| a.required).count();
    println!("{}", required);
}
