// kind = "pass"
// stdout = "a first false\nb first false\ntrue true\ngate false\n9 true\n"
// exit = 0
// ---
// `call_once_force` hands its closure a `&OnceState`, and the state word belongs to
// the value it is a field of.
//
// `OnceState::is_poisoned` is `false` on both calls: nothing in this build unwinds a
// closure, so no `Once` reaches rustc's poisoned word, and a `OnceState` that
// answered `true` would be claiming a panic that never happened. The second call's
// closure prints nothing because the first one already completed the `Once`.
//
// Two separate `Once`s and one inside a struct field are here on purpose: one shared
// word behind the type would complete `b` when `a` ran, and the struct's `label` read
// back beside `at.is_completed()` is what shows the word living in the value rather
// than beside it.
use std::sync::Once;

struct Gate {
    at: Once,
    label: i64,
}

fn main() {
    let a = Once::new();
    let b = Once::new();
    a.call_once_force(|st| println!("a first {}", st.is_poisoned()));
    a.call_once_force(|st| println!("a second {}", st.is_poisoned()));
    b.call_once_force(|st| println!("b first {}", st.is_poisoned()));
    println!("{} {}", a.is_completed(), b.is_completed());

    let gate = Gate { at: Once::new(), label: 9 };
    gate.at.call_once_force(|st| println!("gate {}", st.is_poisoned()));
    gate.at.call_once_force(|st| println!("gate again {}", st.is_poisoned()));
    println!("{} {}", gate.label, gate.at.is_completed());
}
