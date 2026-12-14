// kind = "pass"
// stdout = "4 4 3 6\n"
// exit = 0
//
// A declaration may give its trailing type parameters defaults, and a use that
// writes no argument list at all takes them: `struct Span<T>` with `T` defaulting to `i64`
// written `Span` is `Span<i64>`, in a field's type, in a body's annotation, and inside
// another application (`Pair<Span>`, where the default has to be filled before
// the outer application is checked). `anyhow` writes exactly this — its
// `struct ErrorImpl<E>` with `E` defaulting to `()` appears as `Own<ErrorImpl>` in nineteen places — and
// every one of them was `E0107 missing generics for struct`, on a program rustc
// builds.
//
// The default is a real type, not a placeholder: the field it fills is laid out
// and read at the type the declaration named, which is why the numbers come from
// arithmetic on it rather than from printing the type's name.
// ---
struct Span<T = i64> {
    lo: T,
    hi: T,
}

impl Span<i64> {
    fn width(&self) -> i64 {
        self.hi - self.lo
    }
}

struct Pair<T> {
    first: T,
    second: T,
}

struct Holder {
    // A field's type, written bare: the default is `i64`.
    span: Span,
    pair: Pair<Span>,
}

fn main() {
    let span = Span { lo: 3i64, hi: 7i64 };
    // A binding's annotation, written bare.
    let annotated: Span = Span { lo: 1i64, hi: 4i64 };
    let pair = Pair { first: Span { lo: 0i64, hi: 2i64 }, second: Span { lo: 6i64, hi: 12i64 } };
    let holder = Holder { span: Span { lo: 3i64, hi: 7i64 }, pair };
    println!(
        "{} {} {} {}",
        holder.span.width(),
        span.width(),
        annotated.width(),
        holder.pair.second.width()
    );
}
