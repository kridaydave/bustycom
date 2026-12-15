// A loop label written in a `macro_rules!` transcriber is renamed with the
// expansion, and every `break`/`continue` that expansion writes and that names it
// moves with it. Two things are pinned here: `continue 'outer` inside the macro has
// to reach the `loop` the macro wrote — an expansion whose jump only left the inner
// `while` would count 30 hits instead of 10 — and a `'outer` the call site writes
// afterwards is a different loop of the same spelling, which the rename keeps apart.
macro_rules! spin {
    ($n:expr) => {{
        let mut rounds = 0;
        let mut hits = 0;
        'outer: loop {
            rounds += 1;
            if rounds > $n {
                break 'outer;
            }
            let mut i = 0;
            while i < $n {
                i += 1;
                hits += 1;
                if i == 2 {
                    continue 'outer;
                }
            }
        }
        (rounds, hits)
    }};
}

pub fn main() {
    let (rounds, hits) = spin!(5);
    println!("rounds {} hits {}", rounds, hits);

    let mut n = 0;
    'outer: loop {
        loop {
            n += 1;
            break 'outer;
        }
    }
    println!("mine {}", n);
}
