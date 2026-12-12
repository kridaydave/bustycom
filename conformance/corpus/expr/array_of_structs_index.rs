// kind = "pass"
// stdout = "1\n2\n3\nsum 6\n3 5 7\n13 11 9\n"
// exit = 0
//
// An array of structs is indexed by its element's own width, so every element reads
// back what was stored, and a sum over them adds all of them. The same holds when the
// array is a struct's own field.
//
// On master the elements after the first came back as 0 in an array of one-byte structs
// (`1`, `2`, `0`, sum 3 where rustc says 6) and in an array of three-byte ones (`3 5 0`),
// and 0 is a valid element of the type, so only the values said anything was wrong. The
// native encoder stored each element at full word width: a one-byte struct through
// `store %A %v, ptr %p` fell to its eight-byte store, so writing element 1 overran the
// struct temporary that held element 2 — the byte it clobbered was the next element's
// value, which is why the wrong answer looked plausible. The layer that decides the width
// is the native encoder in `busty-codegen`; the LLVM arm was right all along.
// ---
struct A { v: u8 }
struct T { x: u8, y: u8, z: u8 }
struct Holder { arr: [A; 3], tail: u8 }
fn main() {
    let arr = [A { v: 1 }, A { v: 2 }, A { v: 3 }];
    let mut i = 0;
    let mut sum = 0u8;
    while i < 3 {
        println!("{}", arr[i].v);
        sum = sum + arr[i].v;
        i = i + 1;
    }
    println!("sum {}", sum);
    let tri = [T { x: 1, y: 2, z: 3 }, T { x: 4, y: 5, z: 6 }, T { x: 7, y: 8, z: 9 }];
    println!("{} {} {}", tri[0].z, tri[1].y, tri[2].x);
    let h = Holder { arr: [A { v: 11 }, A { v: 12 }, A { v: 13 }], tail: 9 };
    println!("{} {} {}", h.arr[2].v, h.arr[0].v, h.tail);
}
