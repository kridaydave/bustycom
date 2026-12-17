// kind = "pass"
// stdout = "scope body\nguard ran\nscope ended\nbefore drop\nguard ran\nafter drop\ntwo guards\nnamed ran\nguard ran\ntwo ended\noption true\nguard ran\noption ended\nmanual 0\nmanual ended\nin take\nguard ran\ndone\n"
// exit = 0
//
// A zero-sized type with a `Drop` impl is how a scope guard, a thread-local guard and
// a `pin!`-style wrapper are written, and this build ran none of them: every release
// site asked `size_of(..) > 0` before it ran a destructor, and a zero-sized value
// answers 0.
//
// The binding's drop statement was skipped before the type was even looked at
// (`if irwrite::is_void(item, root) { continue }`), so `let _g = Guard;` printed
// nothing and exited 0 — silent in every direction, which is why nothing caught it.
// `std::mem::drop` had the same guard in its own lowering, and the frame's unwind
// record filtered zero-sized locals out, so a guard missing at scope end was missing
// on a panic path too.
//
// A value with no storage still owes its destructor, and rustc hands it a dangling
// address at the type's own alignment: that address is what this build now passes,
// through `inttoptr`, to the glue the type already had. The `ManuallyDrop` block is
// the control — the one wrapper that must *not* run the guard — and the by-value
// parameter shows a guard dropped at the end of the callee's body rather than the
// caller's scope.
// ---
use std::mem::ManuallyDrop;

struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        println!("guard ran");
    }
}

struct Named;

impl Drop for Named {
    fn drop(&mut self) {
        println!("named ran");
    }
}

fn take(_g: Guard) {
    println!("in take");
}

fn main() {
    {
        let _g = Guard;
        println!("scope body");
    }
    println!("scope ended");
    {
        let g = Guard;
        println!("before drop");
        std::mem::drop(g);
        println!("after drop");
    }
    {
        let _first = Guard;
        let _second = Named;
        println!("two guards");
    }
    println!("two ended");
    {
        let held = Some(Guard);
        println!("option {}", held.is_some());
    }
    println!("option ended");
    {
        let m = ManuallyDrop::new(Guard);
        println!("manual {}", std::mem::size_of_val(&m));
    }
    println!("manual ended");
    take(Guard);
    println!("done");
}
