// kind = "pass"
// stdout = "parsed 6\n"
// exit = 0
//
// `Send` and `Sync` are auto traits: rustc implements both for every type whose
// parts are, and no crate writes the `impl`. A *call*'s argument and a generic
// parameter's written bound already read that way here (`bound_holds_args` answers
// an auto trait for every type, because this build has one thread of control and
// the promise is kept by every value it compiles). An `impl`'s own header did not:
// `trait Parse: Clone + Send + Sync` with `type Value: Send + Sync` refused
// `impl Parse for Numbers { type Value = String }` — `the trait bound `String:
// Send` is not satisfied: the bound on `Value` requires it` — on a program rustc
// compiles, which is what clap_builder's `TypedValueParser` is and every
// ecosystem trait carrying the pair is.
// ---
trait Parse: Clone + Send + Sync {
    type Value: Clone + Send + Sync;

    fn parse(&self) -> Self::Value;
}

#[derive(Clone)]
struct Numbers;

impl Parse for Numbers {
    type Value = String;

    fn parse(&self) -> String {
        String::from("parsed")
    }
}

fn parsed<T: Parse>(parser: &T) -> T::Value {
    parser.parse()
}

fn main() {
    println!("{} {}", parsed(&Numbers), Numbers.parse().len());
}
