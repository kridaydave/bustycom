// kind = "pass"
// stdout = "4 10\n"
// exit = 0
//
// `impl<const N: usize, T: Show> Show for [T; N]` called on an array this build
// reaches through a `&[T; N]` parameter, beside the same method called on a local
// of another length: the pair the callee is handed is built from the array's bytes
// in both spellings — the place itself for the local, one dereference in for the
// reference — and `N` is settled from each receiver's own length.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Val(i64);

impl Show for Val {
    fn show(&self) -> i64 {
        self.0
    }
}

impl<const N: usize, T: Show> Show for [T; N] {
    fn show(&self) -> i64 {
        let mut total = 0;
        for e in self {
            total += e.show();
        }
        total
    }
}

fn through_reference(a: &[Val; 4]) -> i64 {
    a.show()
}

fn main() {
    let a: [Val; 1] = [Val(4)];
    let four: [Val; 4] = [Val(1), Val(2), Val(3), Val(4)];
    println!("{} {}", a.show(), through_reference(&four));
}
