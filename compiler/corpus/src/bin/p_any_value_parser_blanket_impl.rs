// A blanket impl selected by an associated-type equality — clap_builder's
// `impl<T, P> AnyValueParser for P where T: Any + Clone, P: TypedValueParser<Value = T>`:
// the parser's own binding settles `T`, both for a concrete parser and for a
// generic one, and a call through the object reaches the blanket impl's body.
trait Parser {
    type Value: Clone;
    fn parse(&self) -> i64;
}

trait AnyParser {
    fn go(&self) -> i64;
    fn kind(&self) -> &'static str;
}

impl<T, P> AnyParser for P
where
    T: Clone + Send + Sync + 'static,
    P: Parser<Value = T>,
{
    fn go(&self) -> i64 {
        self.parse()
    }
    fn kind(&self) -> &'static str {
        "generic"
    }
}

struct BoolParser;

impl Parser for BoolParser {
    type Value = bool;
    fn parse(&self) -> i64 {
        11
    }
}

struct PairParser<T>(T);

impl<T: Clone> Parser for PairParser<T> {
    type Value = T;
    fn parse(&self) -> i64 {
        23
    }
}

fn main() {
    let a = BoolParser;
    let d: &dyn AnyParser = &a;
    println!("{} {}", d.go(), d.kind());
    let b: PairParser<i64> = PairParser(5i64);
    let r: &PairParser<i64> = &b;
    let e: &dyn AnyParser = r;
    println!("{} {}", e.go(), e.kind());
}
