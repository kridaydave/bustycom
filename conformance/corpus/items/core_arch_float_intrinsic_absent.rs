// kind = "refuse"
// stdout = "absent at the import\n"
// exit = 0
// code = "BUSTY002"
//
// A float vector op is not one of the integer intrinsics this build lowers, and
// it is refused where a crate imports it, with the intrinsic's own name in the
// message rather than a body that would answer a different number. The refusal
// is the rule, not the backlog: `_mm_add_ps` is decided by the instruction at a
// rounding boundary and this backend decides nothing there, so an emulation
// wearing its name would be a silent miscompile. The integer set it does lower
// is `core_arch_x86_64_integer_ops`.
// ---
use core::arch::x86_64::_mm_add_ps;

fn main() {
    println!("absent at the import");
}
