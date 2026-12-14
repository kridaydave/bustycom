// kind = "pass"
// stdout = "5 1\n3\n5\n"
// exit = 0
//
// A trait impl whose self type is an `Option` of the impl's own parameter:
// `impl<T: Mk> Mk for Option<T>`. This was refused at the header — an option had
// no template row to key an open shape against — and is now a header a call
// settles: the payload binds `T` from the receiver, and the block's bodies are
// reached at the instantiation the call asks for.
//
// The first two numbers are the whole point. `Option<Val>` has an impl answering
// `5`/`1` and its payload `Val` answers `3`; the receiver is an option, so the
// option's block is the one that runs. A lookup that fell through to the payload's
// method would print `3 0` and pass any check that only asks whether the
// program compiles. `None` still runs the declared method: a value's method does
// not depend on its tag.
//
// Both methods are here because the row has to prove the *whole* block is reached,
// not only its first method: a registration that files one method and drops the
// rest answers the second call with `E0599` about a method the source writes.
// ---
trait Mk {
    fn mk(&self) -> i64;
    fn tag(&self) -> i64;
}

struct Val(i64);

impl Mk for Val {
    fn mk(&self) -> i64 {
        self.0
    }
    fn tag(&self) -> i64 {
        0
    }
}

impl<T: Mk> Mk for Option<T> {
    fn mk(&self) -> i64 {
        5
    }
    fn tag(&self) -> i64 {
        1
    }
}

fn main() {
    let some = Some(Val(3));
    println!("{} {}", some.mk(), some.tag());
    println!("{}", Val(3).mk());
    let none: Option<Val> = None;
    println!("{}", none.mk());
}
