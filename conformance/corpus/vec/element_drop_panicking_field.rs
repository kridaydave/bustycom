// kind = "pass"
// stdout = "field 3 7\ndropE 1\ndropE 2\ndropE 3\ncaught true\ntuple 2 9\ndropF 1\ndropF 2\ncaught true\ntwo 1\ndropE 1\ndropE 2\ndropE 3\ncaught true\nnested 1\ndropE 1\ndropE 2\ndropE 3\ncaught true\nowner 3 5\nowner drop\ndropG 1\ndropG 2\ndropG 3\ncaught true\n"
// exit = 0
//
// A vector reached through something *else's* release, with an element whose
// destruction panics: a struct's field, a tuple's element, a second field of the
// same struct, a struct held by a `Vec`, and a struct whose own `Drop::drop`
// panics before any field is released.
//
// The field's vector is released by the struct's glue function, not by the frame
// that holds the struct, and the release cursor lived in that glue's frame. The
// panic then unwound past a frame that clears the struct's drop flag before the
// call — which is what keeps a normal panic from releasing the value twice — and
// nothing anywhere said "resume at element 3", so the tail was simply lost. A glue
// that releases an aggregate now pushes its own unwind record: one entry per field,
// a flag that says the field is still pending and a cursor per element loop, so the
// walk finishes the release the panic interrupted.
//
// Every block pins one exit: `field` the second element, `tuple` the first, `two` a
// move of the struct before it drops, `nested` the same release one call deeper (a
// `Vec<Holder>` element's glue), and `owner` a `Drop::drop` that panics — rustc
// drops the fields of a value whose destructor panicked, and so does this build.
// Each must print every element exactly once: a release that resumed from the front
// would print `dropE 1` twice, which is a second `free` of one allocation.
// ---
use std::panic;

struct E(u32);
impl Drop for E {
    fn drop(&mut self) {
        println!("dropE {}", self.0);
        if self.0 == 2 {
            panic!("destructor");
        }
    }
}

struct F(u32);
impl Drop for F {
    fn drop(&mut self) {
        println!("dropF {}", self.0);
        if self.0 == 1 {
            panic!("destructor");
        }
    }
}

struct Holder {
    v: Vec<E>,
    tag: u8,
}

struct G(u32);
impl Drop for G {
    fn drop(&mut self) {
        println!("dropG {}", self.0);
    }
}

struct Owner {
    v: Vec<G>,
    tag: u8,
}
impl Drop for Owner {
    fn drop(&mut self) {
        println!("owner drop");
        panic!("owner");
    }
}

fn build() -> Vec<E> {
    let mut v: Vec<E> = Vec::new();
    v.push(E(1));
    v.push(E(2));
    v.push(E(3));
    v
}

fn main() {
    let a = panic::catch_unwind(|| {
        let h = Holder { v: build(), tag: 7 };
        println!("field {} {}", h.v.len(), h.tag);
    });
    println!("caught {}", a.is_err());

    let b = panic::catch_unwind(|| {
        let mut v: Vec<F> = Vec::new();
        v.push(F(1));
        v.push(F(2));
        let t: (Vec<F>, u8) = (v, 9);
        println!("tuple {} {}", t.0.len(), t.1);
    });
    println!("caught {}", b.is_err());

    let c = panic::catch_unwind(|| {
        let h = Holder { v: build(), tag: 1 };
        let holder: Holder = h;
        println!("two {}", holder.tag);
    });
    println!("caught {}", c.is_err());

    let d = panic::catch_unwind(|| {
        let mut outer: Vec<Holder> = Vec::new();
        outer.push(Holder { v: build(), tag: 3 });
        println!("nested {}", outer.len());
    });
    println!("caught {}", d.is_err());

    let e = panic::catch_unwind(|| {
        let mut v: Vec<G> = Vec::new();
        v.push(G(1));
        v.push(G(2));
        v.push(G(3));
        let o = Owner { v, tag: 5 };
        println!("owner {} {}", o.v.len(), o.tag);
    });
    println!("caught {}", e.is_err());
}
