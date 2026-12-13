// kind = "pass"
// stdout = "7\n9\n3\n4\n"
// exit = 0
// ---
//
// The legal shapes a trait path with parameters keeps, beside the refusal in
// `errors/trait_path_missing_generics`. `impl core::ops::Add for Meters` writes no
// argument and means `Add<Meters>`, because `trait Add<Rhs = Self>` declares a
// default for the one parameter it takes; `impl From<u8> for Width` and the
// qualified `R: core::ops::RangeBounds<usize>` bound are the same surface written
// the other two ways. Every line is rustc's answer as well as this build's:
//
//   (Meters(3) + Meters(4)).0  -> 7
//   Width::from(9u8).0         -> 9
//   span(1..4)   Excluded end  -> 4 - 1
//   span(2..=5)  Included end  -> 6 - 2
//
// A rule that read a default as an omission it may refuse would refuse the first
// line; a rule that filled a missing required argument from nothing would compile
// the case beside this one.
use core::ops::Bound;

#[derive(Clone, Copy)]
struct Meters(i64);

impl core::ops::Add for Meters {
    type Output = Meters;
    fn add(self, other: Meters) -> Meters {
        Meters(self.0 + other.0)
    }
}

struct Width(u8);

impl From<u8> for Width {
    fn from(n: u8) -> Width {
        Width(n)
    }
}

fn span<R: core::ops::RangeBounds<usize>>(range: R) -> usize {
    let start = match range.start_bound() {
        Bound::Included(v) => *v,
        Bound::Excluded(v) => *v + 1,
        Bound::Unbounded => 0,
    };
    let end = match range.end_bound() {
        Bound::Included(v) => *v + 1,
        Bound::Excluded(v) => *v,
        Bound::Unbounded => 0,
    };
    end - start
}

fn main() {
    let a = Meters(3);
    let b = Meters(4);
    println!("{}", (a + b).0);
    let w: Width = Width::from(9u8);
    println!("{}", w.0);
    println!("{}", span(1..4));
    println!("{}", span(2..=5));
}
