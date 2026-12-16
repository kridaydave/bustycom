// `is_x86_feature_detected!` answers the machine the program *runs* on, so this
// program is judged by running both compilers' binaries here and comparing their
// bytes: every name below is a `cpuid` bit read at run time, and a name answered
// by another feature's bit agrees with rustc only by coincidence.
fn main() {
    println!("sse={}", std::is_x86_feature_detected!("sse"));
    println!("sse2={}", std::is_x86_feature_detected!("sse2"));
    println!("sse3={}", std::is_x86_feature_detected!("sse3"));
    println!("ssse3={}", std::is_x86_feature_detected!("ssse3"));
    println!("sse4.1={}", std::is_x86_feature_detected!("sse4.1"));
    println!("sse4.2={}", std::is_x86_feature_detected!("sse4.2"));
    println!("popcnt={}", std::is_x86_feature_detected!("popcnt"));
    println!("aes={}", std::is_x86_feature_detected!("aes"));
    println!("pclmulqdq={}", std::is_x86_feature_detected!("pclmulqdq"));
    println!("movbe={}", std::is_x86_feature_detected!("movbe"));
    println!("cmpxchg16b={}", std::is_x86_feature_detected!("cmpxchg16b"));
    println!("f16c={}", std::is_x86_feature_detected!("f16c"));
    println!("avx={}", std::is_x86_feature_detected!("avx"));
    println!("avx2={}", std::is_x86_feature_detected!("avx2"));
    println!("fma={}", std::is_x86_feature_detected!("fma"));
    println!("bmi1={}", std::is_x86_feature_detected!("bmi1"));
    println!("bmi2={}", std::is_x86_feature_detected!("bmi2"));
    println!("rdrand={}", std::is_x86_feature_detected!("rdrand"));
    println!("rdseed={}", std::is_x86_feature_detected!("rdseed"));
    println!("sha={}", std::is_x86_feature_detected!("sha"));
    println!("adx={}", std::is_x86_feature_detected!("adx"));
    println!("lzcnt={}", std::is_x86_feature_detected!("lzcnt"));
    println!("avx512f={}", std::is_x86_feature_detected!("avx512f"));
}
