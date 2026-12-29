// kind = "pass"
// stdout = "3 ..=\n"
// exit = 0
//
// A generic function item passed where a `FnOnce` bound settles its parameter
// (`DotDotEq` to `peek`, a `Peek` blanket) and the same constructor called at a
// concrete array both take the arguments the call names: the open clone minted
// while the argument was still a variable must settle before its body is checked.
// ---
#[derive(Clone, Copy)]
struct Span;

struct Error;

type Outcome<T> = Result<T, Error>;

trait IntoSpans<S> {
    fn into_spans(self) -> S;
}

enum TokenMarker {}

impl<S> IntoSpans<S> for TokenMarker {
    fn into_spans(self) -> S {
        match self {}
    }
}

impl IntoSpans<[Span; 3]> for Span {
    fn into_spans(self) -> [Span; 3] {
        [self, self, self]
    }
}

impl IntoSpans<[Span; 3]> for [Span; 3] {
    fn into_spans(self) -> [Span; 3] {
        self
    }
}

trait Token {
    fn peek() -> bool;
    fn display() -> &'static str;
}

trait Peek {
    type Token: Token;
}

impl<F: Copy + FnOnce(TokenMarker) -> T, T: Token> Peek for F {
    type Token = T;
}

struct DotDotDot {
    spans: [Span; 3],
}

fn DotDotDot<S: IntoSpans<[Span; 3]>>(spans: S) -> DotDotDot {
    DotDotDot {
        spans: spans.into_spans(),
    }
}

impl Token for DotDotDot {
    fn peek() -> bool {
        true
    }
    fn display() -> &'static str {
        "..."
    }
}

struct DotDotEq {
    spans: [Span; 3],
}

fn DotDotEq<S: IntoSpans<[Span; 3]>>(spans: S) -> DotDotEq {
    DotDotEq {
        spans: spans.into_spans(),
    }
}

impl Token for DotDotEq {
    fn peek() -> bool {
        true
    }
    fn display() -> &'static str {
        "..="
    }
}

struct Lookahead1;

impl Lookahead1 {
    fn peek<T: Peek>(&self, token: T) -> bool {
        let _ = token;
        T::Token::peek()
    }
}

trait Parse: Sized {
    fn parse(input: ParseStream) -> Outcome<Self>;
}

impl Parse for DotDotDot {
    fn parse(_input: ParseStream) -> Outcome<Self> {
        Ok(DotDotDot(Span))
    }
}

#[derive(Clone, Copy)]
struct ParseStream;

impl ParseStream {
    fn parse<T: Parse>(&self) -> Outcome<T> {
        T::parse(*self)
    }
}

enum RangeLimits {
    Closed(DotDotEq),
}

fn parse_obsolete(input: ParseStream) -> Outcome<RangeLimits> {
    let lookahead = Lookahead1;
    let dot_dot_eq = lookahead.peek(DotDotEq);
    if dot_dot_eq {
        let dot3: DotDotDot = input.parse()?;
        Ok(RangeLimits::Closed(DotDotEq(dot3.spans)))
    } else {
        Err(Error)
    }
}

fn main() {
    match parse_obsolete(ParseStream) {
        Ok(RangeLimits::Closed(tok)) => println!("{} {}", tok.spans.len(), DotDotEq::display()),
        Err(_) => println!("err"),
    }
}
