// kind = "pass"
// stdout = "2\n7\n3\n"
// exit = 0
//
// A zero-sized value as a *tuple member* — the one position the enum-payload and
// parameter fixes do not reach. `(Unit, i32, Unit)` is a tuple of three members
// whose first and third are zero bytes wide, `(Nothing, i32)` is the same pair
// with the other zero-sized shape (a plain unit struct), and `((Unit,), i32)`
// nests one inside another. rustc prints 2, 7, 3 and exits 0; a member written as
// `void` is a module an assembler rejects (`void type only allowed for function
// results` on `alloca { void, i32, void }`), so this case turns that from an arm
// gap no lane could see into a red lane.
// ---
struct Unit;

#[derive(Clone, Copy)]
struct Nothing;

fn main() {
    let u = (Unit, 2i32, Unit);
    println!("{}", u.1);
    let pair = (Nothing, 7i32);
    println!("{}", pair.1);
    let nested = ((Unit,), 3i32);
    println!("{}", nested.1);
}
