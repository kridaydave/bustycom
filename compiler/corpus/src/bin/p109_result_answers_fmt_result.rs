// `Result::map` / `map_err` answering `core::fmt::Result`. The floor declares
// `core::fmt::Result` as a nominal two-variant enum of its own, so an
// instantiation of `Result<(), std::fmt::Error>` is that type and not an
// application of the generic `Result`. MIR's `lower_result_map` read the answer's
// two payload types out of `decompose`, which answers no arguments for a nominal
// type, and indexed the empty list: an internal error
// (`busty-mir/src/lib.rs:7612`, `index out of bounds: the len is 0 but the index
// is 1`) rather than a refusal or a program. `serde_json`'s
// `value/mod.rs:277-282` writes this shape (`to_writer(..).map_err(|_| fmt::Error)`)
// and reaches it with every wall behind it cleared.
//
// Both arms are asserted: the `Err` path runs the closure and answers `Err`, the
// `Ok` path runs neither and carries the payload, `map`'s answer takes its payload
// from the closure and carries the error, and the `?`-terminated form stops the
// body. The generic-`Result` answer beside them must keep working unchanged.
fn checked(code: u8) -> std::fmt::Result {
    let attempt: Result<(), u8> = Err(code);
    attempt.map_err(|_| std::fmt::Error)?;
    println!("unreachable");
    Ok(())
}

fn passed() -> std::fmt::Result {
    let attempt: Result<(), u8> = Ok(());
    attempt.map_err(|_| {
        println!("wrong arm");
        std::fmt::Error
    })
}

fn widened(n: u8) -> std::fmt::Result {
    let value: Result<u8, std::fmt::Error> = Ok(n);
    value.map(|v| println!("carried {}", v))
}

fn main() {
    println!("{}", checked(7).is_err());
    println!("{}", passed().is_ok());
    println!("{}", widened(3).is_ok());
    let kept: Result<u8, u8> = Ok(5);
    let mapped = kept.map_err(|e| e + 1u8);
    match mapped {
        Ok(v) => println!("kept {}", v),
        Err(e) => println!("lost {}", e),
    }
}
