// kind = "pass"
// stdout = "rounds 6 hits 10\nmine 1\n"
// exit = 0
//
// A label a transcriber writes and jumps to inside the same expansion is one
// name, so it survives the rename whole: `continue 'outer` has to leave the
// `while` and take the outer `loop`'s next turn, and every turn of that loop
// resets `i` — so `hits` is 10, and 30 for an expansion whose jumps only left the
// inner loop. The `'outer` the caller writes afterwards is a different loop of
// the same spelling: the two names never meet, which is what rustc's hygiene says
// and what the rename preserves.
// ---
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

fn main() {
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
