// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// a nested `fn` declared inside a macro-expanded method body is in that body's
// scope: the macro writes `fn inner` and the method calls it beside the call
// ---
trait Peek {
    fn peek(cursor: u32) -> bool;
}

fn peek_impl(cursor: u32, peek: fn(u32) -> bool) -> bool {
    peek(cursor)
}

macro_rules! impl_peek {
    ($name:ty) => {
        impl Peek for $name {
            fn peek(cursor: u32) -> bool {
                fn inner(x: u32) -> bool {
                    x == 1
                }
                peek_impl(cursor, inner)
            }
        }
    };
}

struct Lit;
impl_peek!(Lit);

fn main() {
    println!("{}", Lit::peek(1));
}
