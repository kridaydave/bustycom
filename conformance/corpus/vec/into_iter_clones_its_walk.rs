// kind = "pass"
// stdout = "2 2 8 1 3\n"
// exit = 0
//
// `#[derive(Clone)]` on a struct whose field is a `vec::IntoIter`, and the walk's
// own `clone`. The derive expands each field to a `clone` call, so the impl has to
// exist on `alloc::vec::IntoIter` itself: `anyhow`'s `ChainState::Buffered` holds
// one and the derive answered `E0599` on `Iter` rather than finding the standard
// library's row.
//
// The element is a borrowed object, which is the second half of the same sentence:
// `impl<T: Clone> Clone for IntoIter<T>` asks `&dyn Mark: Clone`, and that holds by
// rustc's `impl<T: ?Sized> Clone for &T`. The numbers separate the two buffers —
// the copy is walked to the end (`sum` 3 + 5) while the original still counts its
// two elements, so a shared buffer or a shallow copy of the walk would show here.
// `plain` is the same call with no derive involved, and `linked` the `Option` half
// of `ChainState`, which clones through the same borrow.
// ---
extern crate alloc;

use alloc::vec::{self, Vec};

trait Mark {
    fn mark(&self) -> u32;
}

struct Three;
impl Mark for Three {
    fn mark(&self) -> u32 {
        3
    }
}

struct Five;
impl Mark for Five {
    fn mark(&self) -> u32 {
        5
    }
}

#[derive(Clone)]
enum ChainState<'a> {
    Linked {
        next: Option<&'a (dyn Mark + 'static)>,
    },
    Buffered {
        rest: vec::IntoIter<&'a (dyn Mark + 'static)>,
    },
}

impl<'a> ChainState<'a> {
    fn left(&self) -> usize {
        match self {
            ChainState::Buffered { rest } => rest.len(),
            ChainState::Linked { next } => match next {
                Some(_) => 1,
                None => 0,
            },
        }
    }
}

fn main() {
    let three = Three;
    let five = Five;
    let mut elements: Vec<&(dyn Mark + 'static)> = Vec::new();
    elements.push(&three);
    elements.push(&five);

    let original = ChainState::Buffered {
        rest: elements.into_iter(),
    };
    let copy = original.clone();
    let before = original.left();
    let mut sum = 0u32;
    match copy {
        ChainState::Buffered { rest } => {
            let mut walk = rest;
            while walk.len() > 0 {
                sum += walk.next().unwrap().mark();
            }
        }
        ChainState::Linked { next } => {
            let _ = next;
        }
    }
    let after = original.left();

    let held: &(dyn Mark + 'static) = &three;
    let linked = ChainState::Linked { next: Some(held) };
    let linked_left = linked.clone().left();

    let mut plain_source: Vec<u32> = Vec::new();
    plain_source.push(1);
    plain_source.push(2);
    plain_source.push(3);
    let plain = plain_source.into_iter().clone();

    println!("{} {} {} {} {}", before, after, sum, linked_left, plain.len());
}
