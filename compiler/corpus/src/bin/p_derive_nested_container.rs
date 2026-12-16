// A container whose element is itself a container, under the two derives that
// read it without copying it: `Debug` prints the element at every depth and
// `Clone` gives each level a buffer of its own. `refusals/derive_clone_nested_container.rs`
// is the row this program retires: a `Vec<Vec<i64>>` field used to be refused by
// name ("this build walks one container at a time"), and the walk steps into the
// element's shape now.
//
// The shapes are the ones `clap_builder 4.6.10` writes at
// `src/parser/matches/matched_arg.rs:15`: a `Vec<Vec<AnyValue>>` whose element is a
// container and whose element type prints through an impl of its own, beside a
// `Vec<Vec<OsString>>`-shaped text field. `Tagged` here is the manual `Debug`
// impl, so the derive's walk reaches an impl row rather than another derive.

#[derive(Clone)]
struct Tagged {
    n: u8,
}

impl std::fmt::Debug for Tagged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tagged(");
        f.write_str(if self.n == 1 { "one" } else { "other" });
        f.write_str(")")
    }
}

#[derive(Clone, Debug)]
struct Matched {
    indices: Vec<usize>,
    vals: Vec<Vec<Tagged>>,
    raw_vals: Vec<Vec<String>>,
    slots: [Vec<i64>; 2],
    deep: Vec<Vec<Vec<u8>>>,
}

#[derive(Debug)]
enum Shape {
    Grid(Vec<Vec<u8>>),
    Slots { rows: Vec<Option<String>>, tag: Tagged },
    Empty,
}

fn main() {
    let mut vals: Vec<Vec<Tagged>> = Vec::new();
    vals.push(vec![Tagged { n: 1 }, Tagged { n: 2 }]);
    vals.push(Vec::new());
    let mut raw: Vec<Vec<String>> = Vec::new();
    raw.push(vec![String::from("a"), String::from("bb")]);
    let mut deep: Vec<Vec<Vec<u8>>> = Vec::new();
    deep.push(vec![vec![1u8, 2], Vec::new()]);
    let arg = Matched {
        indices: vec![0usize, 2],
        vals: vals,
        raw_vals: raw,
        slots: [vec![7i64], Vec::new()],
        deep: deep,
    };
    println!("{:?}", arg);

    let mut rows: Vec<Option<String>> = Vec::new();
    rows.push(Some(String::from("x")));
    rows.push(None);
    println!("{:?}", Shape::Grid(vec![vec![1u8, 2], vec![]]));
    println!("{:?}", Shape::Slots { rows: rows, tag: Tagged { n: 3 } });
    println!("{:?}", Shape::Empty);

    let mut copy = arg.clone();
    copy.vals.push(vec![Tagged { n: 4 }]);
    copy.raw_vals.push(vec![String::from("c")]);
    println!("{} {} {}", arg.vals.len(), copy.vals.len(), arg.raw_vals.len());
    let row = &copy.vals[0];
    println!("{}", row.len());
    let empty = &copy.vals[2];
    println!("{}", empty.len());
    let slot = &copy.slots[0];
    println!("{}", slot.len());
    let mid = &copy.deep[0];
    let leaf = &mid[0];
    println!("{}", leaf.len());
    let empty_text = &copy.raw_vals[1];
    println!("{}", empty_text.len());
}
