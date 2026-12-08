// Fixed-size arrays: the type with its length, the literal, the repeat form, an
// index in a loop, an array as a parameter and as a return value, an array of
// structs, and `&arr` read as a slice.
struct Point {
    x: i32,
    y: i32,
}

fn total(a: [i32; 4]) -> i32 {
    let mut sum = 0;
    let mut i = 0;
    while i < 4 {
        sum = sum + a[i];
        i = i + 1;
    }
    sum
}

fn doubled(a: [i32; 3]) -> [i32; 3] {
    let mut out = [0; 3];
    let mut i = 0;
    while i < 3 {
        out[i] = a[i] * 2;
        i = i + 1;
    }
    out
}

fn main() {
    let a = [1, 2, 3];
    println!("{}", a[0]);
    println!("{}", a[2]);

    let zeros = [0; 5];
    println!("{}", zeros[4]);

    let four = [10, 20, 30, 40];
    println!("{}", total(four));

    let d = doubled(a);
    println!("{}", d[1]);

    let points = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }];
    println!("{}", points[1].x);
    println!("{}", points[0].y);

    let table = [7, 8, 9, 10];
    let mut acc = 0;
    let mut k = 0;
    while k < 4 {
        if table[k] > 8 {
            acc = acc + table[k];
        }
        k = k + 1;
    }
    println!("{}", acc);

    let s = &table;
    println!("{}", s[2]);
}
