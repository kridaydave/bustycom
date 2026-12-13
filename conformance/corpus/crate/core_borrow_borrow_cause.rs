// kind = "refuse"
// code = "BUSTY002"
// phrase = "an impl's trait argument cannot be `?Sized` in this build"
// stdout = "7\n"
// exit = 0
//
// A coded refusal must say what it owes. `core::borrow` ships as a module and
// `Borrow` is not built in it yet — that names the module, and a crate reading it
// learns where the name would have come from but not what would have to land. The
// clause after it (`NOT_BUILT_REASONS` in `busty-resolve`) names the construct:
// an impl's trait argument cannot be `?Sized` here, and the blanket
// `impl<T> Borrow<T> for T` registers without answering a method call.
//
// The `phrase` in the header is what makes that a contract rather than a comment:
// the rig fails this row under `wrong-phrase` if the sentence stops carrying it, or
// if it carries something else. The program is one rustc compiles and prints `7`
// for, so the row is a wall this build owes, not a program it is right to reject.
// ---
use core::borrow::Borrow;

fn take<T, B: Borrow<T>>(b: B) -> T
where
    T: Copy,
{
    *b.borrow()
}

fn main() {
    println!("{}", take(7u64));
}
