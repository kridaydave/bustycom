// kind = "pass"
// stdout = "2 x\n1 x\n0 x\n3\n"
// exit = 0
//
// The same head over a type of the program's own: `Steps` has an `impl Iterator`
// whose `Item` is a pair, and `for (i, c) in steps` destructures each item as it
// arrives. A `for` over a bare name on this type already worked; the pair head
// was refused by name before it reached the walk, so this row is the one that
// tells the head's pattern from the iterator's shape.
// ---
struct Steps {
    n: usize,
}

impl Iterator for Steps {
    type Item = (usize, char);
    fn next(&mut self) -> Option<(usize, char)> {
        if self.n == 0 {
            return None;
        }
        self.n = self.n - 1;
        Some((self.n, 'x'))
    }
}

fn main() {
    let steps = Steps { n: 3 };
    let mut total = 0;
    for (i, c) in steps {
        println!("{} {}", i, c);
        total = total + i;
    }
    println!("{}", total);
}
