// A field read off a chain's answer after a formatting argument has used another
// read in the same body — the family reported as "a `&T` from a chain reads the
// wrong struct if a format argument used it earlier", where `g.id` printed the found
// group's id and `g.args.len()` printed `0` for that same group.
//
// The report's shape is here first (`bound_len` / `unwrapped_len`), and beside it the
// controls it named: the same read with no formatting argument, the read taken before
// the argument, the argument placed between two chains, only one chain in the file,
// and a second lookup answer read as a count, an element by index, a field of that
// element and a `for`-sum. A projection off by a field, or a second chain reading the
// first chain's local, would show as one line's length disagreeing with another
// line's id.
//
// This is a program, not a row, because it is the shape `corpus_diff` compares
// against a live `rustc`: it needs no recorded bytes to stay honest.
//
// On this tree every line prints what rustc prints, and
// `valgrind --leak-check=full --error-exitcode=1` is clean — so the reported wrong
// value is not reachable through this program here. It stays as the instrument the
// family did not have.

#[derive(PartialEq, Debug)]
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
        println!("bound_len id={}", g.id.n);
        g.args.len()
    }

    fn unwrapped_len(&self, x: &Id) -> usize {
        self.groups.iter().find(|g| g.id == *x).unwrap().args.len()
    }

    fn len_without_a_format(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        g.args.len()
    }

    fn len_before_the_format(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        let n = g.args.len();
        println!("early id={}", g.id.n);
        n
    }

    fn format_between_two_chains(&self, x: &Id, y: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("between id={}", g.id.n);
        let h = self.groups.iter().find(|g| g.id == *y).unwrap();
        g.args.len() + 10 * h.args.len()
    }

    fn count_after_a_format(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("count id={}", g.id.n);
        g.args.iter().count()
    }

    fn index_after_a_format(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("index id={}", g.id.n);
        g.args[1].n as usize
    }

    fn nested_field_after_a_format(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("nested id={}", g.id.n);
        g.args.last().unwrap().n as usize
    }

    fn sum_after_a_format(&self, x: &Id) -> u64 {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("sum id={}", g.id.n);
        let mut n = 0u64;
        for a in g.args.iter() {
            n += a.n as u64;
        }
        n
    }

    fn index_after_a_format_in_place(&self, x: &Id) -> usize {
        self.groups.iter().find(|g| g.id == *x).unwrap().args[1].n as usize
    }

    fn two_reads_of_one_answer(&self, x: &Id) -> usize {
        let g = self.groups.iter().find(|g| g.id == *x).unwrap();
        println!("twice id={} args={}", g.id.n, g.args.len());
        g.args.len() * 100 + g.id.n as usize
    }
}

fn only_one_chain(x: &Id, cmd: &Cmd) -> usize {
    let g = cmd.groups.iter().find(|g| g.id == *x).unwrap();
    println!("one id={}", g.id.n);
    g.args.len()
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
    println!("{} {}", cmd.bound_len(&x), cmd.unwrapped_len(&x));
    println!("{}", cmd.len_without_a_format(&x));
    println!("{}", cmd.len_before_the_format(&x));
    println!("{}", cmd.format_between_two_chains(&x, &y));
    println!("{}", cmd.count_after_a_format(&x));
    println!("{}", cmd.index_after_a_format(&x));
    println!("{}", cmd.nested_field_after_a_format(&x));
    println!("{}", cmd.sum_after_a_format(&x));
    println!("{}", cmd.two_reads_of_one_answer(&x));
    println!("{} {}", cmd.bound_len(&x), cmd.bound_len(&x));
    println!("{} {:?}", cmd.len_without_a_format(&x), cmd.unwrapped_len(&x));
    println!("{:?} {:?}", cmd.groups.iter().find(|g| g.id == x).unwrap().args, cmd.groups.iter().find(|g| g.id == x).unwrap().args);
    println!("{} {}", cmd.index_after_a_format_in_place(&x), cmd.index_after_a_format_in_place(&x));
    println!("{}", only_one_chain(&x, &cmd));
}
