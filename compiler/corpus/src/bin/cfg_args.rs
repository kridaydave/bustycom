fn add2(a: u64, b: u64) -> u64 { a + b }

pub fn main() {
    let mut total = 0u64;
    #[cfg(feature = "small")]
    { total += 1000; }
    #[cfg(not(feature = "small"))]
    { total += add2(1, 2); }
    let args = add2(1,
        #[cfg(not(feature = "small"))] 2,
        #[cfg(feature = "small")] 100,
    );
    println!("{} {}", total, args);
}
