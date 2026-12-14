// kind = "pass"
// stdout = "3 4 9\n"
// exit = 0
//
// A user trait's method on a raw-pointer receiver: `impl<T> Pointer for *const T`
// and `impl<T> Pointer for *mut T`, called as `p.distance(other)`. This is memchr
// 2.8.4's `end.distance(start)` (`src/arch/all/memchr.rs:136`), the error that stood
// between the crate and compiling once its closures inferred.
//
// Three facts, in the order the lines prove them:
//
// 1. an impl whose self type is `*const T` is a *blanket* impl — no receiver's head
//    is its head, so a call reaches it only by asking the candidate list by name;
// 2. a `*mut` receiver picks its own impl before the `*mut` → `*const` coercion, or
//    both impls apply and the call reads as ambiguous for a program rustc accepts;
// 3. a `*mut` receiver with no impl of its own still reaches the `*const` one, which
//    is what a coercion may do and a match may not.
// ---
trait Pointer {
    fn distance(self, origin: Self) -> usize;
}

impl<T> Pointer for *const T {
    fn distance(self, origin: *const T) -> usize {
        if self as usize >= origin as usize {
            3
        } else {
            0
        }
    }
}

impl<T> Pointer for *mut T {
    fn distance(self, origin: *mut T) -> usize {
        if self as usize >= origin as usize {
            4
        } else {
            1
        }
    }
}

trait ConstOnly {
    fn tag(self) -> usize;
}

impl<T> ConstOnly for *const T {
    fn tag(self) -> usize {
        9
    }
}

fn main() {
    let x = 5u64;
    let a: *const u64 = &x;
    let b: *const u64 = &x;
    let m: *mut u64 = &x as *const u64 as *mut u64;
    println!("{} {} {}", a.distance(b), m.distance(m), m.tag());
}
