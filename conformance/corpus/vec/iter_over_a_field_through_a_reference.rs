// kind = "pass"
// stdout = "15 2 2\n15\n34 2 6\n"
// exit = 0
//
// A chain over a field read through a reference — clap_builder's
// `self.groups.iter().find(|grp| grp.id == *g).expect(..).args.iter()`
// (`src/builder/command.rs:5059`). The buffer walked is the pointee's, not a
// temporary of the chain's own block, and rustc builds the program.
//
// This build copied the field out of the reference into a temporary of the chain's
// block and then dropped that temporary: the copy shortened the pointee's vector to
// nothing (and freed its buffer), so the walk read an empty sequence and the
// pointee's own release freed the same buffer a second time. The field is now read
// where it lies, through the pointer the reference is.
//
// The shapes below are the ones a caller writes: the chain written in place in a
// `for` head and as a `collect`/`count` receiver, the same over a bound `find`
// answer, and a chain over an array field (whose view shares the same place). The
// last line runs each chain again after the vector has grown, so a buffer the walk
// had freed would be read, and released twice, by the statements that follow.
// ---
#[derive(PartialEq)]
struct Id(u64);

struct Grp {
    id: Id,
    args: Vec<Id>,
}

struct Row {
    cells: [u8; 3],
}

struct Cmd {
    groups: Vec<Grp>,
    rows: Vec<Row>,
}

impl Cmd {
    fn sum_of_args(&self, x: &Id) -> u64 {
        let mut n = 0;
        for a in self.groups.iter().find(|grp| grp.id == *x).unwrap().args.iter() {
            n += a.0;
        }
        n
    }

    fn count_of_args(&self, x: &Id) -> usize {
        self.groups.iter().find(|grp| grp.id == *x).unwrap().args.iter().count()
    }

    fn bound_count(&self, x: &Id) -> usize {
        let grp = self.groups.iter().find(|grp| grp.id == *x).unwrap();
        grp.args.iter().count()
    }

    fn sum_of_cells(&self, first: u8) -> u32 {
        let mut n = 0u32;
        for cell in self.rows.iter().find(|row| row.cells[0] == first).unwrap().cells.iter() {
            n += *cell as u32;
        }
        n
    }
}

fn main() {
    let mut cmd = Cmd {
        groups: vec![
            Grp { id: Id(1), args: vec![Id(2), Id(3)] },
            Grp { id: Id(4), args: vec![Id(5), Id(10)] },
        ],
        rows: vec![Row { cells: [1, 2, 3] }, Row { cells: [4, 5, 6] }],
    };
    println!("{} {} {}", cmd.sum_of_args(&Id(4)), cmd.count_of_args(&Id(1)), cmd.bound_count(&Id(4)));
    println!("{}", cmd.sum_of_cells(4));
    cmd.groups.push(Grp { id: Id(7), args: vec![Id(30), Id(4)] });
    println!("{} {} {}", cmd.sum_of_args(&Id(7)), cmd.bound_count(&Id(4)), cmd.sum_of_cells(1));
}
