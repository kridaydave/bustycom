// kind = "pass"
// stdout = "2 43\n43\n43\n40 1\n40 3\nbuffered 1\nnone 0\n"
// exit = 0
//
// A *fat reference* as a container element: `&dyn Trait` is two words — the
// value's address beside its table's — so a slot that holds one is two words wide
// and every walk of the sequence steps by that width. `anyhow` writes exactly this
// twice (`ChainState::{ Linked { next: Option<&dyn StdError> }, Buffered { rest:
// vec::IntoIter<&dyn StdError> } }`, `chain.rs:22`), and before this row the
// element had no row at all, so the vector, the array and the iterator were each
// refused where they were declared.
//
// The numbers are read through every route an element takes: an index inside a
// `while` (`2 43`), the `for x in &v` binding — which is a *pointer to* the pair,
// so a dispatch written on it read the slot's address as the object's two words
// and crashed — `v.iter()` and `next()`, `pop`, an array of two, and an
// `IntoIter` field reached through a `match` on both variants. `Two` answers ten
// times what `One` does, so an element read through the wrong table prints 4
// instead of 40 rather than nothing.
// ---
extern crate alloc;

use alloc::vec::{self, Vec};

trait Step {
    fn at(&self) -> i64;
}

struct One {
    n: i64,
}

impl Step for One {
    fn at(&self) -> i64 {
        self.n
    }
}

struct Two {
    n: i64,
}

impl Step for Two {
    fn at(&self) -> i64 {
        self.n * 10
    }
}

enum Chain<'a> {
    Linked {
        next: Option<&'a dyn Step>,
    },
    Buffered {
        rest: vec::IntoIter<&'a dyn Step>,
    },
}

fn walk(steps: &mut Vec<&dyn Step>) -> i64 {
    let mut total = 0;
    let mut i = 0;
    while i < steps.len() {
        total += steps[i].at();
        i += 1;
    }
    total
}

fn main() {
    let one = One { n: 3 };
    let two = Two { n: 4 };

    let mut steps: Vec<&dyn Step> = Vec::new();
    steps.push(&one);
    steps.push(&two);
    println!("{} {}", steps.len(), walk(&mut steps));

    let mut by_loop = 0;
    for step in &steps {
        by_loop += step.at();
    }
    println!("{}", by_loop);

    let mut cursor = steps.iter();
    let mut by_cursor = 0;
    while let Some(step) = cursor.next() {
        by_cursor += step.at();
    }
    println!("{}", by_cursor);

    match steps.pop() {
        Some(step) => println!("{} {}", step.at(), steps.len()),
        None => println!("none"),
    }

    let pair: [&dyn Step; 2] = [&two, &one];
    println!("{} {}", pair[0].at(), pair[1].at());

    let buffered = Chain::Buffered { rest: steps.into_iter() };
    match buffered {
        Chain::Buffered { rest } => println!("buffered {}", rest.len()),
        Chain::Linked { next } => match next {
            Some(step) => println!("linked {}", step.at()),
            None => println!("linked none"),
        },
    }

    let empty: Vec<&dyn Step> = Vec::new();
    let linked = Chain::Linked { next: None };
    match linked {
        Chain::Linked { next } => match next {
            Some(step) => println!("{}", step.at()),
            None => println!("none {}", empty.len()),
        },
        Chain::Buffered { rest } => println!("buffered {}", rest.len()),
    }
}
