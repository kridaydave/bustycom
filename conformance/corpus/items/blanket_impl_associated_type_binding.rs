// kind = "pass"
// stdout = "11\n23\n"
// exit = 0
// ---
// A blanket impl selected by an associated-type binding: `impl<T, P> AnyParser
// for P where T: Clone, P: Parser<Value = T>` reaches a concrete parser through
// the binding its own impl gives (`type Value = bool`), and a generic parser
// through the parameter its header binds (`type Value = T`).
trait Parser {
    type Value: Clone;
    fn parse(&self) -> i64;
}

trait AnyParser {
    fn go(&self) -> i64;
}

impl<T, P> AnyParser for P
where
    T: Clone + Send + Sync + 'static,
    P: Parser<Value = T>,
{
    fn go(&self) -> i64 {
        self.parse()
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
    println!("{}", d.go());
    let b: PairParser<i64> = PairParser(5i64);
    let r: &PairParser<i64> = &b;
    let e: &dyn AnyParser = r;
    println!("{}", e.go());
}
