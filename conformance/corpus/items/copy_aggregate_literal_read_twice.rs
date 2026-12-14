// kind = "pass"
// stdout = "3 7 7\n5 9 1\n1 4\n"
// exit = 0
//
// A `Copy` template's instantiation is `Copy` wherever the value came from. The
// three bindings below are the same type written three ways — an unannotated
// aggregate literal, a repeat of one, and a fully annotated array — and a build
// that answered the open application `One<?0>` instead of `One<u8>` read each of
// them once and answered E0382 on the second use, while rustc copies all three.
// ---
#[derive(Clone, Copy)]
struct One<V> {
    s1: u8,
    v1: V,
}

fn main() {
    let a = One { s1: 3, v1: 7u8 };
    let b = a;
    let c = a;
    let arr = [One { s1: 5, v1: 9u8 }; 2];
    let d = arr;
    let e = arr;
    let typed: [One<u8>; 2] = [One { s1: 1, v1: 2u8 }, One { s1: 3, v1: 4u8 }];
    let f = typed;
    let g = typed;
    println!("{} {} {}", a.s1, b.v1, c.v1);
    println!("{} {} {}", d[1].s1, e[0].v1, f[0].s1);
    println!("{} {}", g[0].s1, g[1].v1);
}
