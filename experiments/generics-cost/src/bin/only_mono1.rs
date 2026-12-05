//! One instantiation of the pipeline: the monomorphised floor for code size.
use generics_cost::collect;

fn main() {
    let n: usize = 200_000;
    let acc = collect::full_mono(&collect::SumKind, n);
    println!("{}", std::hint::black_box(acc));
}
