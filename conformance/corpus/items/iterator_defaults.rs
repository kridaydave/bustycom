// kind = "pass"
// stdout = "count 5\nlast 5\nnth 3\nhint 0 99\noverride 4 4\nfold 15\nreduce 5\nshow 1\nshow 2\nshow 3\nany true\nall false\nfind 3\nposition 0\nmax 5\nmin 1\nempty 0\nnone 0\n"
// exit = 0
//
// rustc's provided `Iterator` methods, reached the way a crate reaches them: a
// type writes `next` (and `size_hint`, when it has one) and inherits the rest
// from the trait's own bodies. `Walk` overrides neither, so its `size_hint` is
// the trait default `(0, None)` — printed as the `99` the case substitutes for a
// missing upper bound — and `Step` overrides it, so the same call reads `(4, 4)`.
//
// The two halves of this row are told apart by bytes rather than by the absence
// of an error: `count`, `last`, `nth`, `fold`, `reduce`, `for_each`, `any`,
// `all`, `find`, `position`, `max` and `min` all run the trait's default body,
// and each answers something a wrong body could not (`nth 3` after two skips,
// `fold 15` from 1+2+3+4+5, `min 1` against `max 5`, `find 3` through a `&Item`
// predicate). `empty 0` and `none 0` are the two empty-walk answers.
//
// Before this landed, every call here was `E0599 no method named … found`, on a
// program rustc accepts, because the spliced `Iterator` declared `next` and
// nothing else — a defect the conformance corpus could not see, since a case
// pinned on an `E####` is not a refusal this build is allowed to emit.
// ---
struct Walk {
    front: u64,
    back: u64,
}

impl Iterator for Walk {
    type Item = u64;

    fn next(&mut self) -> Option<u64> {
        if self.front < self.back {
            self.front = self.front + 1;
            Some(self.front)
        } else {
            None
        }
    }
}

struct Step {
    left: u64,
}

impl Iterator for Step {
    type Item = u64;

    fn next(&mut self) -> Option<u64> {
        if self.left == 0 {
            None
        } else {
            self.left = self.left - 1;
            Some(self.left + 1)
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left as usize, Some(self.left as usize))
    }
}

fn add(acc: u64, x: u64) -> u64 {
    acc + x
}

fn biggest(x: u64, y: u64) -> u64 {
    if x > y {
        x
    } else {
        y
    }
}

fn odd(x: u64) -> bool {
    x % 2 == 1
}

fn is_three(x: &u64) -> bool {
    *x == 3
}

fn show(x: u64) {
    println!("show {}", x);
}

fn main() {
    let a = Walk { front: 0, back: 5 };
    println!("count {}", a.count());
    let b = Walk { front: 0, back: 5 };
    println!("last {}", b.last().unwrap());
    let mut c = Walk { front: 0, back: 5 };
    println!("nth {}", c.nth(2).unwrap());
    let d = Walk { front: 0, back: 5 };
    let hint = d.size_hint();
    let upper = match hint.1 {
        Some(n) => n,
        None => 99,
    };
    println!("hint {} {}", hint.0, upper);
    let e = Step { left: 4 };
    let hint = e.size_hint();
    println!("override {} {}", hint.0, hint.1.unwrap());
    let f = Walk { front: 0, back: 5 };
    println!("fold {}", f.fold(0u64, add));
    let g = Walk { front: 0, back: 5 };
    println!("reduce {}", g.reduce(biggest).unwrap());
    let h = Walk { front: 0, back: 3 };
    h.for_each(show);
    let mut i = Walk { front: 0, back: 5 };
    println!("any {}", i.any(odd));
    let mut j = Walk { front: 0, back: 5 };
    println!("all {}", j.all(odd));
    let mut k = Walk { front: 0, back: 5 };
    println!("find {}", k.find(is_three).unwrap());
    let mut l = Walk { front: 0, back: 5 };
    println!("position {}", l.position(odd).unwrap());
    let m = Walk { front: 0, back: 5 };
    println!("max {}", m.max().unwrap());
    let n = Walk { front: 0, back: 5 };
    println!("min {}", n.min().unwrap());
    let o = Walk { front: 2, back: 2 };
    println!("empty {}", o.count());
    let p = Walk { front: 2, back: 2 };
    println!("none {}", p.max().unwrap_or(0));
}
