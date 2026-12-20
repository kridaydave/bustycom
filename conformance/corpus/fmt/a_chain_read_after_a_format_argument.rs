// kind = "pass"
// stdout = "bound id=4\n3\n3\nearly id=4\n3\nbetween id=4\n3\ncount id=4\n3\nelement id=4\n8\nfield id=4\n9\nsum id=4\n24\n3\n3 3\n8 8\n"
// exit = 0
//
// A field read off a chain answer, after a formatting argument has used an earlier
// read in the same body, is still the same struct.
//
// This row pins a family no other row wrote: **two `find(..)` chains in one file and
// a `format!` argument ahead of the read**. It came in as a report that
// `g.id` printed the found group's id while `g.args.len()` printed `0` for that same
// group — a wrong value on ordinary code that no lane could see, because no case read
// two lookup answers beside a formatting argument.
//
// Every function here prints a value and returns it, so a projection that read a
// different group than the one `find` answered would show as one line's length not
// matching another's id. The controls sit beside the reported shape: the same read
// with no formatting argument, the same read taken before the argument, the argument
// placed between two chains, and only one chain in the file at all. The last three
// methods read the answer three ways — its `len`, an element by index, and a field of
// that element — because a projection off by one field would agree on a length and
// disagree on an element.
//
// The reported wrong value does not reproduce on this tree: the program prints what
// rustc prints, and `valgrind --leak-check=full --error-exitcode=1` is clean on it.
// That is why it is a row and not a fix — the family had no instrument, and now it
// has one.
// ---
#[derive(PartialEq)]
struct Id {
    n: u8,
}

struct Grp {
    id: Id,
    args: Vec<Id>,
}

struct Cmd {
    groups: Vec<Grp>,
}

impl Cmd {
    fn bound_len(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("bound id={}", g.id.n);
        g.args.len()
    }

    fn bound_len_quiet(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        g.args.len()
    }

    fn len_then_print(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        let n = g.args.len();
        println!("early id={}", g.id.n);
        n
    }

    fn between(&self, x: &Id, y: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("between id={}", g.id.n);
        let h = self.groups.iter().find(|g| g.id == *y).unwrap();
        g.args.len() + 10 * h.args.len()
    }

    fn count_of(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("count id={}", g.id.n);
        g.args.iter().count()
    }

    fn element_of(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("element id={}", g.id.n);
        g.args[1].n as usize
    }

    fn field_of(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("field id={}", g.id.n);
        g.args.last().unwrap().n as usize
    }

    fn sum_of(&self, x: &Id) -> u64 {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("sum id={}", g.id.n);
        let mut n = 0u64;
        for a in g.args.iter() {
            n += a.n as u64;
        }
        n
    }

    fn in_place_len(&self, x: &Id) -> usize {
        self.groups.iter().find(|g| g.id == *x).unwrap().args.len()
    }

    fn in_place_index(&self, x: &Id) -> usize {
        self.groups.iter().find(|g| g.id == *x).unwrap().args[1].n as usize
    }
}

fn main() {
    let cmd = Cmd {
        groups: vec![
            Grp { id: Id { n: 1 }, args: vec![] },
            Grp { id: Id { n: 4 }, args: vec![Id { n: 7 }, Id { n: 8 }, Id { n: 9 }] },
            Grp { id: Id { n: 6 }, args: vec![Id { n: 2 }] },
        ],
    };
    let x = Id { n: 4 };
    let y = Id { n: 1 };
    println!("{}", cmd.bound_len(&x));
    println!("{}", cmd.bound_len_quiet(&x));
    println!("{}", cmd.len_then_print(&x));
    println!("{}", cmd.between(&x, &y));
    println!("{}", cmd.count_of(&x));
    println!("{}", cmd.element_of(&x));
    println!("{}", cmd.field_of(&x));
    println!("{}", cmd.sum_of(&x));
    println!("{}", cmd.in_place_len(&x));
    println!("{} {}", cmd.in_place_len(&x), cmd.in_place_len(&x));
    println!("{} {}", cmd.in_place_index(&x), cmd.in_place_index(&x));
}
