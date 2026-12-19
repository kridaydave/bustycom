// kind = "pass"
// stdout = "24\n"
// exit = 0
//
// An array whose length is a module-level `const`, in a function *signature*:
// `fn total(xs: [i64; CAP])`. The same length in a field has always worked — the
// field pass retries the ones that wait for a constant's value — and a signature had
// no such retry, so the type answered nothing at registration and the item was
// refused with "cannot be built in this build" about a length the crate reads a
// line later.
// ---
const CAP: usize = 24;

fn total(xs: [i64; CAP]) -> i64 {
    let mut n = 0;
    for x in xs {
        n += x;
    }
    n
}

fn main() {
    println!("{}", total([1; CAP]));
}
