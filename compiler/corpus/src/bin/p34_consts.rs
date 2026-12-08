// Module-level values: a constant table read by index, a `static`, a constant
// folded from another constant, a constant that builds a tuple struct around an
// array, and a `char` compared with a literal.

const TABLE: [u16; 4] = [10, 20, 30, 40];
const BYTES: [u8; 3] = [1, 2, 3];
static LUT: [i64; 2] = [100, 200];
const ANSWER: i64 = 40 + 2;
const DOUBLED: i64 = ANSWER * 2;
const BRACE: char = '{';

struct Cell([u8; 2]);

const CELL: Cell = Cell([7, 8]);

fn doubled(n: i64) -> i64 {
    n * DOUBLED
}

fn main() {
    println!("{}", TABLE[1]);
    println!("{}", TABLE[0] + TABLE[3]);
    println!("{}", BYTES[2]);
    println!("{}", LUT[1]);
    println!("{}", ANSWER);
    println!("{}", doubled(1));
    println!("{}", CELL.0[1]);
    if BRACE == '{' {
        println!("{}", 9);
    } else {
        println!("{}", 0);
    }
    if BRACE == '}' {
        println!("{}", 0);
    } else {
        println!("{}", 8);
    }
    let mut total = 0;
    for i in 0..4 {
        total = total + TABLE[i];
    }
    println!("{}", total);
}
