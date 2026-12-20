// A chain over a field read through a reference — clap_builder's
// `self.groups.iter().find(|grp| grp.id == *g).expect(INTERNAL_ERROR_MSG).args.iter()`
// (`src/builder/command.rs:5059`), where the walk has to see the buffer the `&Grp`
// points at.
//
// The source of that chain is a field of the pointee, not a temporary of the
// chain's block. This build copied the vector out of the reference into a
// temporary and dropped it at the end of the block: the copy zeroed the pointee's
// length and freed its buffer, so the walk read an empty sequence and the pointee
// freed the same buffer again. The field is now read where it lies.
//
// The shapes here are the ones a caller writes: the chain written in place in a
// `for` head and as a `collect`/`count` receiver, the same over a `find` answer
// bound to a name first, a chain over an array field, a field of a `Box` temporary,
// and a field of a struct literal taken by value. Every one prints what rustc
// prints.

#[derive(PartialEq)]
struct Id {
    name: u64,
}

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

struct Holder {
    args: Vec<u8>,
}

impl Cmd {
    fn sum_of_args(&self, x: &Id) -> u64 {
        let mut n = 0;
        for a in self.groups.iter().find(|grp| grp.id == *x).unwrap().args.iter() {
            n += a.name;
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

fn sum_of_a_boxed_field() -> u32 {
    let mut n = 0u32;
    for x in Box::new(Holder { args: vec![1u8, 2, 3] }).args.iter() {
        n += *x as u32;
    }
    n
}

fn sum_of_a_literal_field() -> u32 {
    let mut n = 0u32;
    for x in (Holder { args: vec![4u8, 5] }).args.iter() {
        n += *x as u32;
    }
    n
}

fn main() {
    let mut cmd = Cmd {
        groups: vec![Grp { id: Id { name: 1 }, args: vec![Id { name: 2 }, Id { name: 3 }] }, Grp { id: Id { name: 4 }, args: vec![Id { name: 5 }, Id { name: 10 }] }],
        rows: vec![Row { cells: [1, 2, 3] }, Row { cells: [4, 5, 6] }],
    };
    println!("{} {} {}", cmd.sum_of_args(&Id { name: 4 }), cmd.count_of_args(&Id { name: 1 }), cmd.bound_count(&Id { name: 4 }));
    println!("{} {} {}", cmd.sum_of_cells(4), sum_of_a_boxed_field(), sum_of_a_literal_field());
    cmd.groups.push(Grp { id: Id { name: 7 }, args: vec![Id { name: 30 }, Id { name: 4 }] });
    println!("{} {} {}", cmd.sum_of_args(&Id { name: 7 }), cmd.bound_count(&Id { name: 4 }), cmd.sum_of_cells(1));
}
