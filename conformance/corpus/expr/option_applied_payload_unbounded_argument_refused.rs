// kind = "error"
// code = "E0277"
// rustc_codes = ["E0277", "E0277", "E0277", "E0277"]
//
// The applied payload's argument does not satisfy the instantiation's own bound, so
// the instantiation this build would have held cannot be built and the program is
// rustc's `E0277` — with rustc's sentence naming the argument. It is the negative of
// `option_of_an_applied_payload`: settling the application must check what the
// template promises, not manufacture a payload for an argument that never held the
// bound. A build that skipped the check would compile this and print `true`.
// ---
trait Named {
    fn name(&self) -> usize;
}

struct Ring<T: Named> {
    start: usize,
    end: T,
}

struct Nameless;

fn main() {
    let o = Some(Ring {
        start: 1,
        end: Nameless,
    });
    println!("{}", o.is_some());
}
