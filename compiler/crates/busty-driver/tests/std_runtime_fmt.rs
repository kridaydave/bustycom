//! The format kernel's own test, as a gate.
//!
//! `std_runtime.c` carries the leaves a `{:spec}` placeholder will call — the
//! integer, float, string and bool conversions, and the `{:?}` escaping — and
//! today no compiled program reaches them, because the format string's specs are
//! refused before codegen. The corpus therefore cannot be their whole check: a
//! case that exercises them from source would refuse, and a case that exercises
//! `{:?}` from source goes through codegen's `FMT_WRITE_STR_DEBUG` rather than
//! through these leaves. This test compiles the shipped file the way the driver
//! compiles it and calls the leaves directly, so the kernel is asserted
//! independently of the plumbing.
//!
//! Three things it exists for:
//!
//! 1. **The block argument.** The escaping leaf used to declare eight bytes to
//!    `snprintf` inside a block with four left. That is fatal rather than
//!    harmless: the driver compiles this file with `-O2 -fPIC`, where Ubuntu's
//!    GCC defines `_FORTIFY_SOURCE`, and the checked `snprintf` aborts the
//!    process — `*** buffer overflow detected ***`, exit 134 — on
//!    `format!("{:?}", "\u{1}")`. The leaf now writes its hex by hand, and this
//!    test compiles it with fortify on and a long control-character string,
//!    which is the shape that overflowed.
//! 2. **The block's bound, exactly.** One input byte becomes at most six output
//!    bytes (`\u{1f}`), plus two quotes. A string of `0x1f` therefore fills
//!    `6 * len + 2` to the byte, and the driver checks that for lengths 1..2000
//!    rather than trusting the arithmetic.
//! 3. **The escaping table's edges.** `{:?}` escapes by scalar value, not by
//!    byte, against a table taken from rustc. A range one value too wide or too
//!    narrow is invisible at the middle of the range and fatal at its edge, so
//!    the values either side of each edge are compared against rustc itself —
//!    compiled here and run on the same codepoints — not against a table
//!    written down by hand.
//!
//! The full sweep of all 1,112,064 scalar values is not here: it writes 1.1M
//! lines and belongs in the review harness, which is where it was run
//! (`handoffs/TBE-318/review/unicode.rs` against `unicode.c` in the crew's
//! drive). What is here is every edge of that sweep, which is the part a table
//! error shows up at.
//!
//! It needs a C compiler and `rustc`, which the shipped build already requires:
//! the link step is `cc`, and the corpus test next door builds programs with
//! rustc. Their absence fails the test rather than skipping it.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The values either side of every edge the escaping table has, plus the ASCII
/// escapes and a printable non-ASCII character on either side of the boundary.
const EDGES: &[u32] = &[
    0x00, 0x01, 0x09, 0x0a, 0x0d, 0x1f, 0x20, 0x21, 0x22, 0x5c, 0x7e, 0x7f, 0x9f, 0xa0, 0xa1,
    0xac, 0xad, 0xae, 0x2ff, 0x300, 0x301, 0x36f, 0x370, 0x200a, 0x200b, 0x200c, 0x2027, 0x2028,
    0x2029, 0x20dc, 0x20dd, 0x20de, 0xd7ff, 0xe000, 0xe001, 0xf8ff, 0xfeff, 0xff00, 0xfff8, 0xfff9,
    0xffff, 0x10000, 0x1d172, 0x1d173, 0x10fffe, 0x10ffff,
];

/// The four escaping shapes, as the bytes rustc writes for them: one control
/// character, two in one string, the quote and the backslash, and a NUL.
const FIXED: &[(&str, &str, &str)] = &[
    ("one", "\\001", "225c757b317d22"),
    ("two", "\\001\\002", "225c757b317d5c757b327d22"),
    ("quotes", "q\\\"\\\\t", "22715c225c5c7422"),
    ("nul", "\\000", "225c3022"),
];

/// The driver: it declares the leaves `std_runtime.c` defines and calls them the
/// way codegen will, from a translation unit of its own.
const DRIVER: &str = r#"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    int32_t width;
    int32_t precision;
    int32_t fill;
    int32_t align;
    int32_t sign;
    int32_t alt;
    int32_t zero;
    int32_t radix;
    int32_t upper;
    int32_t exp;
    int32_t debug;
    int32_t bits;
} busty_spec;

const char *busty_fmt_str_spec(const char *text, size_t len, size_t *out_len, const busty_spec *spec);
const char *busty_fmt_i64_spec(int64_t value, size_t *out_len, const busty_spec *spec);

static void print_hex(const char *text, size_t len) {
    for (size_t i = 0; i < len; i++) {
        printf("%02x", (unsigned char)text[i]);
    }
}

/* `{:?}` of `text`, as `id<TAB>hex`. */
static void quoted(const char *id, const char *text, size_t len) {
    busty_spec spec = {-1, -1, ' ', 0, 0, 0, 0, 10, 0, 0, 1, 0};
    size_t n = 0;
    const char *out = busty_fmt_str_spec(text, len, &n, &spec);
    printf("%s\t", id);
    print_hex(out, n);
    printf("\n");
    free((void *)out);
}

/* One scalar value as UTF-8, the way a `&str` holds it. */
static size_t encode(uint32_t code, char *out) {
    if (code < 0x80) {
        out[0] = (char)code;
        return 1;
    }
    if (code < 0x800) {
        out[0] = (char)(0xC0 | (code >> 6));
        out[1] = (char)(0x80 | (code & 0x3F));
        return 2;
    }
    if (code < 0x10000) {
        out[0] = (char)(0xE0 | (code >> 12));
        out[1] = (char)(0x80 | ((code >> 6) & 0x3F));
        out[2] = (char)(0x80 | (code & 0x3F));
        return 3;
    }
    out[0] = (char)(0xF0 | (code >> 18));
    out[1] = (char)(0x80 | ((code >> 12) & 0x3F));
    out[2] = (char)(0x80 | ((code >> 6) & 0x3F));
    out[3] = (char)(0x80 | (code & 0x3F));
    return 4;
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: driver cap|long|fixed|edges <codepoints...>\n");
        return 2;
    }
    if (strcmp(argv[1], "cap") == 0) {
        /* The widest escape is `\u{1f}`: six output bytes per input byte, plus
         * the two quotes. A `0x1f` string fills the block to its last byte. */
        for (size_t len = 1; len <= 2000; len++) {
            char *text = (char *)malloc(len);
            if (text == NULL) {
                return 3;
            }
            memset(text, 0x1F, len);
            busty_spec spec = {-1, -1, ' ', 0, 0, 0, 0, 10, 0, 0, 1, 0};
            size_t n = 0;
            const char *out = busty_fmt_str_spec(text, len, &n, &spec);
            if (n != len * 6 + 2) {
                printf("len %zu gave %zu bytes, wanted %zu\n", len, n, len * 6 + 2);
                return 1;
            }
            free((void *)out);
            free(text);
        }
        /* Some bytes leave room: `0x01` is five, a quote is two, a two-byte
         * character is one column. */
        for (size_t len = 1; len <= 2000; len += 7) {
            char *text = (char *)malloc(len);
            if (text == NULL) {
                return 3;
            }
            for (size_t i = 0; i < len; i++) {
                text[i] = (char)(i % 2 == 0 ? 0x01 : 0xA0);
            }
            busty_spec spec = {-1, -1, ' ', 0, 0, 0, 0, 10, 0, 0, 1, 0};
            size_t n = 0;
            const char *out = busty_fmt_str_spec(text, len, &n, &spec);
            if (n > len * 6 + 2) {
                printf("len %zu gave %zu bytes, over the %zu-byte block\n", len, n, len * 6 + 2);
                return 1;
            }
            free((void *)out);
            free(text);
        }
        printf("cap ok\n");
        return 0;
    }
    if (strcmp(argv[1], "long") == 0) {
        /* The shape that overflowed: a long string of control characters. */
        size_t len = 4096;
        char *text = (char *)malloc(len);
        if (text == NULL) {
            return 3;
        }
        memset(text, 0x01, len);
        busty_spec spec = {-1, -1, ' ', 0, 0, 0, 0, 10, 0, 0, 1, 0};
        size_t n = 0;
        const char *out = busty_fmt_str_spec(text, len, &n, &spec);
        printf("%zu\t", n);
        print_hex(out, n < 16 ? n : 16);
        printf("\t");
        print_hex(out + (n > 16 ? n - 16 : 0), n > 16 ? 16 : 0);
        printf("\n");
        free((void *)out);
        free(text);
        return 0;
    }
    if (strcmp(argv[1], "fixed") == 0) {
        quoted("one", "\001", 1);
        quoted("two", "\001\002", 2);
        quoted("quotes", "q\"\\t", 4);
        quoted("nul", "\000", 1);
        return 0;
    }
    if (strcmp(argv[1], "edges") == 0) {
        for (int i = 2; i < argc; i++) {
            uint32_t code = (uint32_t)strtoul(argv[i], NULL, 0);
            if (code >= 0xD800 && code <= 0xDFFF) {
                continue;
            }
            char text[4];
            size_t len = encode(code, text);
            quoted(argv[i], text, len);
        }
        return 0;
    }
    if (strcmp(argv[1], "intexp") == 0) {
        /* An integer in exponent form at an arbitrary precision: the shape whose
         * mantissa is `precision + 1` digits, so the leaf has to size its blocks
         * from the spec rather than from a u64's twenty digits. */
        if (argc < 4) {
            fprintf(stderr, "usage: driver intexp <precision> <value> [upper]\n");
            return 2;
        }
        busty_spec spec = {-1, (int32_t)strtol(argv[2], NULL, 10), ' ', 0, 0, 0, 0, 10,
                           argc > 4 ? atoi(argv[4]) : 0, 1, 0, 64};
        size_t n = 0;
        const char *out = busty_fmt_i64_spec((int64_t)strtoll(argv[3], NULL, 10), &n, &spec);
        printf("%s\t", argv[2]);
        fwrite(out, 1, n, stdout);
        printf("\n");
        free((void *)out);
        return 0;
    }
    fprintf(stderr, "unknown mode %s\n", argv[1]);
    return 2;
}
"#;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-fmt-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The C compiler and its arguments, read the way the driver reads `CC`: a
/// command line, so `ccache cc` stands where `cc` does here too.
fn cc() -> (String, Vec<String>) {
    let named = std::env::var("CC").unwrap_or_else(|_| "cc".to_owned());
    let mut words: Vec<String> = named.split_whitespace().map(str::to_owned).collect();
    let program = match words.is_empty() {
        true => "cc".to_owned(),
        false => words.remove(0),
    };
    (program, words)
}

/// Build the driver beside the shipped runtime, both with the flags the driver
/// uses — `-O2 -fPIC`, and `_FORTIFY_SOURCE=3` so the checked libc wrappers are
/// the ones the test exercises.
fn build(name: &str) -> PathBuf {
    let dir = scratch(name);
    let runtime = dir.join("std_runtime.c");
    std::fs::write(&runtime, include_str!("../src/std_runtime.c")).expect("the runtime is written out");
    let source = dir.join("driver.c");
    std::fs::write(&source, DRIVER).expect("the driver is written out");
    let object = dir.join("std_runtime.o");
    let binary = dir.join("driver");
    let (program, words) = cc();
    let compile = |arguments: &[&std::ffi::OsStr], label: &str| {
        let built = Command::new(&program)
            .args(&words)
            .args(["-O2", "-fPIC", "-D_FORTIFY_SOURCE=3"])
            .args(arguments)
            .output()
            .expect("the C compiler runs");
        assert!(
            built.status.success(),
            "{program} refused {label}: {}",
            String::from_utf8_lossy(&built.stderr)
        );
    };
    let object_arg = object.as_os_str();
    let runtime_arg = runtime.as_os_str();
    compile(&[OsStr::new("-c"), OsStr::new("-o"), object_arg, runtime_arg], "the std runtime");
    compile(
        &[OsStr::new("-o"), binary.as_os_str(), source.as_os_str(), object_arg],
        "the format driver",
    );
    binary
}

fn run(binary: &Path, args: &[&str]) -> (String, bool) {
    let ran = Command::new(binary).args(args).output().expect("the driver runs");
    (
        String::from_utf8_lossy(&ran.stdout).trim().to_owned(),
        ran.status.success(),
    )
}

/// The escaping leaf survives the flags the driver builds it with, and its block
/// is filled to the byte at the widest escape — the abort `_FORTIFY_SOURCE`
/// caught, and the arithmetic that made it possible.
#[test]
fn the_escaping_block_is_sized_to_what_it_writes() {
    let binary = build("cap");
    let (stdout, ok) = run(&binary, &["cap"]);
    assert!(ok, "the driver aborted or failed:\n{stdout}");
    assert_eq!(stdout, "cap ok", "the capacity sweep printed `{stdout}`");
    let (long, ok) = run(&binary, &["long"]);
    assert!(ok, "a 4096-byte control string aborted the driver:\n{long}");
    // `\u{1}` is five bytes, so 4096 of them are 20480 between two quotes.
    assert!(
        long.starts_with("20482\t"),
        "a 4096-byte control string escaped to `{}`",
        long.split('\t').next().unwrap_or("")
    );
}

/// The escaping leaf writes what rustc writes: the fixed ASCII shapes against
/// their bytes, and then the value either side of every edge of the table
/// against rustc itself, compiled and run on the same codepoints.
#[test]
fn escaping_matches_rustc_at_every_edge() {
    let binary = build("edges");

    let (fixed, ok) = run(&binary, &["fixed"]);
    assert!(ok, "the fixed cases failed:\n{fixed}");
    let expected: Vec<String> = FIXED
        .iter()
        .map(|(id, _, hex)| format!("{id}\t{hex}"))
        .collect();
    assert_eq!(fixed.lines().collect::<Vec<_>>(), expected, "the ASCII escapes moved");

    let points: Vec<String> = EDGES.iter().map(|cp| format!("0x{cp:x}")).collect();
    let mut argv: Vec<&str> = vec!["edges"];
    argv.extend(points.iter().map(String::as_str));
    let (ours, ok) = run(&binary, &argv);
    assert!(ok, "the edge sweep failed:\n{ours}");

    let reference = rustc_reference(&points);
    assert_eq!(
        ours, reference,
        "the leaf's escaping diverges from rustc on the table's edges"
    );
}

/// The same sweep through real rustc: one line per codepoint, `cp<TAB>hex-of-
/// {:?}-of-the-one-character-string`.
fn rustc_reference(points: &[String]) -> String {
    let dir = scratch("rustc");
    let source = dir.join("edges.rs");
    let literals: Vec<String> = points
        .iter()
        .map(|point| format!("(\"{point}\", {point}u32)"))
        .collect();
    std::fs::write(
        &source,
        format!(
            "fn main() {{\n    for (label, code) in [{}] {{\n        let c = char::from_u32(code).unwrap();\n        let mut s = String::new();\n        s.push(c);\n        let shown = format!(\"{{:?}}\", s);\n        print!(\"{{}}\\t\", label);\n        for b in shown.as_bytes() {{ print!(\"{{:02x}}\", b); }}\n        println!();\n    }}\n}}\n",
            literals.join(", ")
        ),
    )
    .expect("the reference is written out");
    let binary = dir.join("edges");
    let built = Command::new("rustc")
        .arg("-O")
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("rustc runs");
    assert!(
        built.status.success(),
        "rustc refused the reference: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(&binary).output().expect("the reference runs");
    assert!(ran.status.success(), "the reference failed to run");
    String::from_utf8_lossy(&ran.stdout).trim().to_owned()
}

/// An integer in exponent form sizes its mantissa from the precision, not from a
/// `u64`'s twenty digits.
///
/// This is the guard the class needs, not one instance of it. A corpus case
/// proves the block is big enough at the precisions that case happens to write;
/// this drives `busty_fmt_i64_spec` itself, in the C file the driver ships,
/// compiled with the flags the driver compiles it with (`-O2 -D_FORTIFY_SOURCE=3`).
/// On the tree before the fix it names the failure rather than showing it: the
/// checked `snprintf` aborts at `{:.22e}` with `*** buffer overflow detected ***`
/// and the test fails with `signal: 6 (SIGABRT)` — where a corpus case at a
/// different precision would have printed a plausible wrong number and passed
/// whatever the case did not write.
///
/// The expected bytes are rustc's own: this test binary's `format!` is the
/// reference, so no table is written down by hand. The spread is every boundary
/// the old blocks had — 21 (the last precision whose body fit), 22 (the abort),
/// 23 and 24 (the digit block's own size), 40, 100, 1000, 4096 and 65535 (the
/// `u16::MAX` a format string caps a precision at) — crossed with values that
/// take the rounding and carry branches (`99` and `950` carry, `i64::MIN` takes
/// the full twenty digits, `0` keeps one).
#[test]
fn an_integer_exponent_spec_sizes_its_mantissa_from_the_precision() {
    let binary = build("intexp");
    for precision in [0usize, 1, 5, 16, 17, 20, 21, 22, 23, 24, 40, 100, 1000, 4096, 65535] {
        for value in [0i64, 1, 7, 15, 25, 99, 950, 999, 12345, -1, -12345, i64::MIN, i64::MAX] {
            let ran = Command::new(&binary)
                .args(["intexp", &precision.to_string(), &value.to_string()])
                .output()
                .expect("the driver runs");
            assert!(
                ran.status.success(),
                "`{{:.{precision}e}}` of {value} aborted the leaf ({}): {}",
                ran.status,
                String::from_utf8_lossy(&ran.stderr)
            );
            let rendered = String::from_utf8_lossy(&ran.stdout);
            let shown = rendered.strip_prefix(&format!("{precision}\t")).unwrap_or(&rendered);
            assert_eq!(shown.trim_end(), format!("{value:.precision$e}"), "`{{:.{precision}e}}` of {value}");
        }
    }
    // The uppercase flag changes the exponent's letter and nothing else.
    let ran = Command::new(&binary)
        .args(["intexp", "40", "12345", "1"])
        .output()
        .expect("the driver runs");
    assert!(ran.status.success(), "the uppercase leaf aborted: {}", String::from_utf8_lossy(&ran.stderr));
    let rendered = String::from_utf8_lossy(&ran.stdout);
    let shown = rendered.strip_prefix("40\t").unwrap_or(&rendered);
    assert_eq!(shown.trim_end(), format!("{:.40E}", 12345i64));
}
