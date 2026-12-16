// kind = "pass"
// stdout = "sse2 dispatch ran\n"
// exit = 0
//
// A run-time CPU-feature query, which rustc answers by calling a detection
// routine in the standard library (`::std_detect::detect::__is_feature_detected
// ::avx2()`, one `cpuid` cached per process) rather than by folding a constant.
// This build answers it the same way: the macro expands to
// `core::arch::x86_64::__busty_cpu_feature(<id>)`, one `cpuid` (plus the `XCR0`
// check the vector features need) in the C runtime every binary links. So the
// answer is the running machine's and never the compiling host's.
//
// `sse2` is the one name whose answer is the same on every host this case can
// run on — it is in the x86_64 baseline every one of those CPUs has — so the
// bytes below are a fact about the architecture and not about the machine. A
// build that folded the macro to `false` prints the other line; the per-feature
// `cpuid` bits are pinned by `compiler/corpus/src/bin/p63_cpu_features.rs`, whose
// lane runs rustc's binary beside this build's and compares them.
//
// The name is what this case used to assert: it was a `refuse` row while the
// query had no runtime behind it, and it kept its name because the record's path
// is the case's identity. The line it now covers is the one `memchr`'s `avx2`
// kernel meets at `src/arch/x86_64/avx2/memchr.rs:101`.
// ---
fn main() {
    if std::is_x86_feature_detected!("sse2") {
        println!("sse2 dispatch ran");
    } else {
        println!("sse2 missing, which an x86_64 target does not allow");
    }
}
