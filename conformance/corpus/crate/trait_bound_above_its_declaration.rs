// kind = "pass"
// stdout = "span 7\n"
// exit = 0
//
// A trait bound written above the trait it names, in a module that comes first.
// Pass 2 folds a bound before the named trait's parameter row exists, so the
// row was the only record of the arity and the bound read as `trait takes 0
// generic arguments but 1 generic argument was supplied` (E0107). syn's
// token.rs writes `S: IntoSpans<Span>` against `trait IntoSpans<S>` in
// span.rs, which comes later in the crate.
// ---
mod token {
    use crate::span::IntoSpans;
    use crate::span::Span;

    pub struct Group {
        pub span: Span,
    }

    pub fn group<S: IntoSpans<Span>>(span: S) -> Group {
        Group { span: span.into_spans() }
    }
}

mod span {
    #[derive(Clone, Copy)]
    pub struct Span(pub i64);

    pub trait IntoSpans<S> {
        fn into_spans(self) -> S;
    }

    impl IntoSpans<Span> for Span {
        fn into_spans(self) -> Span {
            self
        }
    }
}

fn main() {
    let group = token::group(span::Span(7));
    println!("span {}", group.span.0);
}
