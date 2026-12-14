// kind = "pass"
// stdout = "0 1\n2\n5\n"
// exit = 0
//
// `core::convert::Infallible` — the error type of an operation that cannot fail.
// It is an empty enum, as in rustc, so its only reading is 0 bytes at align 1, and
// nothing constructs one. The shapes here are the ones a crate asks for: the name
// as a trait's argument (`impl<T> Context<T, Infallible> for Option<T>`, how anyhow
// gives an `Option` a `context`), the name as the `E` of a `Result` that is never
// `Err`, and both paths — `std::convert` and `core::convert` — naming one type: the
// impl is written through `core` and the value that selects it is typed through
// `std`, which is a missing-impl error if the two paths declared two types.
//
// The `Err` arm is written even though no value can reach it: this build does not
// read an empty enum as uninhabited, so a `match` leaving `Err` out is an ordinary
// `E0004` here where rustc accepts it. That refusal is the next wall and is not
// what this case measures — removing the declaration in `pipeline.rs` drops this
// case to two `BUSTY002`s (the import and the impl's trait argument).
// ---
use core::convert::Infallible;

trait Answer {
    fn answer(self) -> u8;
}

impl Answer for Result<u8, Infallible> {
    fn answer(self) -> u8 {
        match self {
            Ok(value) => value,
            Err(_) => 0,
        }
    }
}

fn produce() -> Result<u8, Infallible> {
    Ok(5)
}

fn main() {
    println!("{} {}", core::mem::size_of::<Infallible>(), core::mem::align_of::<Infallible>());
    let ok: Result<u8, std::convert::Infallible> = Ok(2);
    println!("{}", ok.answer());
    println!("{}", produce().answer());
}
