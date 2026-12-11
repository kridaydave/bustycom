// kind = "pass"
// stdout = "1 2\n-5000\n42\n"
// exit = 0
// ---
// Two large stack arrays in one frame, and a large-frame helper called
// before a local array: both shapes once segfaulted (exit -11) at the
// default stack limit. The temp pool put the widest aggregate behind every
// slot, so the frame for the first shape grew to ~8.6 MiB — past the 8 MiB
// default stack — and no prologue probing grew the stack page by page.
fn bigsum() -> i64 {
    let mut arr = [0i64; 10000];
    let mut s: i64 = 0;
    let mut i = 0;
    while i < 10000 {
        arr[i] = i as i64 - 5000;
        i += 1;
    }
    let mut j = 0;
    while j < 10000 {
        s += arr[j];
        j += 1;
    }
    s
}

fn main() {
    let mut a = [0i64; 10000];
    let mut b = [0i64; 10000];
    a[9999] = 1;
    b[9999] = 2;
    println!("{} {}", a[9999], b[9999]);
    println!("{}", bigsum());
    let mut c = [0u8; 1000];
    c[999] = 42;
    println!("{}", c[999]);
}
