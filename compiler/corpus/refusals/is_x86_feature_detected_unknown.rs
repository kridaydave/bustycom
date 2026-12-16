// Refused by name. (rustc refuses it too: "unknown x86 target feature".)
//
// The one shape of `is_x86_feature_detected!` this build must keep refusing is a
// name whose `cpuid` bit it does not have. Answering `false` there would compile a
// program that prints a different line from the one rustc builds, which is the
// mistake the macro used to be refused altogether for; naming the feature and the
// list the runtime does answer keeps the refusal about the program rather than
// about the macro.
fn main() {
    if std::is_x86_feature_detected!("avx9") {
        println!("avx9");
    } else {
        println!("portable");
    }
}
