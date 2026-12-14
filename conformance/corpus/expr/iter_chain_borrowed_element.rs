// kind = "refuse"
// stdout = "1\n"
// exit = 0
// code = "BUSTY002"
// phrase = "an iterator chain over `Arg` elements"
// ---
// A chain over a borrowed vector whose element owns a buffer — clap's
// `args.iter().filter(|a| a.required).count()` and every builder that counts what it
// kept. rustc prints `1`; this build declines the chain, because an item is a value
// here and reading a `String` out of a borrowed element would hand out a buffer the
// vector still frees.
//
// The item is what the wall is about: the same chain over `i64` elements is the
// shape `iter_chain_methods.rs` passes, and reading one element by hand
// (`args[0].id.len()`) is accepted.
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
