// kind = "pass"
// stdout = "[2, 10, 20]\n[0]\n[]\n"
// exit = 0
//
// `Formatter::debug_list`, `DebugList::entry`, `DebugList::entries` and
// `DebugList::finish`: the entries one after another inside `[` and `]`, `entries`
// walking an iterator of them, and `[]` for a list that wrote none.
// ---
use core::fmt::{self, Debug};

struct Row {
    cells: Vec<i64>,
}

impl Debug for Row {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut list = f.debug_list();
        list.entry(&self.cells.len());
        list.entries(self.cells.iter());
        list.finish()
    }
}

struct Blank;

impl Debug for Blank {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_list().finish()
    }
}

fn main() {
    println!("{:?}", Row { cells: vec![10, 20] });
    println!("{:?}", Row { cells: vec![] });
    println!("{:?}", Blank);
}
