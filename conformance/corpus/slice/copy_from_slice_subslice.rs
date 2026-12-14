// kind = "pass"
// stdout = "4 119 122\n0 7 9\n"
// exit = 0
//
// The shape csv-core writes: a `&mut [u8]` subslice of a buffer takes the bytes
// of a source slice whose length the subslice is cut to. The second line proves
// the write lands at the subslice's own offset — `tail[0]` is untouched and the
// three copied bytes start at `tail[1]`, so a copy into the base rather than the
// view prints different numbers.
// ---
fn fill(out: &mut [u8], data: &[u8]) -> usize {
    out[..data.len()].copy_from_slice(data);
    data.len()
}

fn main() {
    let mut buffer = [0u8; 8];
    let n = fill(&mut buffer[..], b"wxyz");
    println!("{} {} {}", n, buffer[0], buffer[3]);
    let mut tail = [0u8; 4];
    {
        let back = &mut tail[1..];
        back.copy_from_slice(&[7, 8, 9]);
    }
    println!("{} {} {}", tail[0], tail[1], tail[3]);
}
