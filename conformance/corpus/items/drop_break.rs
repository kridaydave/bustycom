// kind = "pass"
// stdout = "drop 0\ndrop 1\nend\n"
// exit = 0
//
// `Drop` on a `break`: the loop body's locals are dropped on the way out, once per
// turn, and the value the loop leaves behind is not dropped again.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn main() {
    let mut i = 0;
    while i < 2 {
        let d = Noisy { id: i };
        i = i + 1;
        if i == 2 {
            break;
        }
    }
    println!("end");
}
