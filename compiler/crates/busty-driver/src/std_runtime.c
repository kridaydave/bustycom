/* The runtime leaves `std`'s surface needs and no source body can write:
 * float formatting, the format-specifier leaves, `str::replace`, and the
 * checkpoint `catch_unwind` arms.
 *
 * Compiled by the same `cc` the link step already requires and linked into
 * every binary, exactly as `hashmap_runtime.c` is. Everything here is a leaf:
 * the compiler writes the signatures, the shapes and the branches.
 *
 * Floats follow rustc's rule, which is shortest round-trip digits laid out
 * two ways. The digits are the shortest decimal that reads back to the same
 * bits: the value's exact expansion — `%.800e`, which for a double is its own
 * digits and then padding, since the longest one is 751 — rounded at one, two,
 * three … significant digits until the result reads back through `strtod` (9
 * digits suffice for an `f32`, 17 for an `f64`). Ties round away from zero,
 * the direction Rust's search takes and `%g`'s round-half-to-even does not.
 * `ryu` would find the same digits; this finds them by asking the library for
 * the expansion and rounding it here, which is slower per print and correct by
 * construction. `Display` writes those digits as a full decimal with no
 * exponent and no trailing `.0`; `Debug` writes exponent form when the decimal
 * exponent is at least 16 or at most -5 (and the value is not zero), and
 * otherwise the full decimal with `.0` appended when it carries no fraction.
 * `NaN`, `inf` and `-inf` spell themselves in both, and the sign of `-0.0`
 * survives in both.
 *
 * `malloc` failure writes one line to stderr and exits 101, rustc's
 * allocation-failure status, as the map runtime does.
 */

#include <math.h>
#include <setjmp.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* Whether a procedural-macro expansion is running in this process. The
 * `proc_macro` surface's `is_available()` reads this, so a dependency crate
 * linked into a proc-macro dylib (proc-macro2) sees the same answer as the
 * dylib's own crate: rustc's runtime flag, not a compile-time constant. The
 * generated `busty_proc_macro_expand_v1` sets it around the expansion. */
static int busty_proc_macro_active = 0;

int busty_proc_macro_active_get(void) {
    return busty_proc_macro_active;
}

int busty_proc_macro_active_enter(void) {
    int was = busty_proc_macro_active;
    busty_proc_macro_active = 1;
    return was;
}

void busty_proc_macro_active_leave(int was) {
    busty_proc_macro_active = was;
}

static void busty_std_oom(void) {
    static const char message[] = "memory allocation failed\n";
    if (write(2, message, sizeof message - 1) < 0) {
        /* the exit below is the diagnostic that matters */
    }
    exit(101);
}

static void *busty_std_alloc(size_t bytes) {
    void *p = malloc(bytes == 0 ? 1 : bytes);
    if (p == NULL) {
        busty_std_oom();
    }
    return p;
}

/* ------------------------------------------------------------------ floats */

/* The exact decimal expansion of a finite, non-zero value: `digits` (no sign,
 * no point), `*ndigits` significant digits, and `*exp10`, the decimal exponent
 * of the first digit. Both `NaN` and `inf` are spelled before any caller asks
 * for digits, and zero before any caller asks for a shortest form.
 *
 * A double's expansion is finite, and the longest one — `2^-1074`'s — is 751
 * significant digits, so the 800 the `%e` asks for can never round: what is
 * left in `buf` is the value's own digits and then padding zeros. */
static void busty_exact_digits(double value, char *digits, int *ndigits, int *exp10) {
    char buf[840];
    snprintf(buf, sizeof buf, "%.800e", value);
    int n = 0;
    int exp = 0;
    for (char *p = buf; *p != '\0'; p++) {
        if (*p == '-') {
            continue;
        }
        if (*p == 'e') {
            exp = atoi(p + 1);
            break;
        }
        if (*p == '.') {
            continue;
        }
        digits[n++] = *p;
    }
    while (n > 1 && digits[n - 1] == '0') {
        n--;
    }
    *ndigits = n;
    *exp10 = exp;
    digits[n] = '\0';
}

/* `digits` × 10^exp10 rounded to `p` significant digits, ties away from zero.
 *
 * Away from zero is the rule Rust's shortest-digit search uses and the one
 * `%g` does not: an `f32` holding 1543608.25 is `1543608.3` in rustc and
 * `1543608.2` under round-half-to-even, because at that digit it is exactly
 * half way between the two shortest forms. Trailing zeros are stripped, so the
 * answer is a shortest form for its own rounding. */
static void busty_round_digits(const char *digits, int ndigits, int exp10, int p, char *out, int *out_ndigits, int *out_exp10) {
    if (p > ndigits) {
        p = ndigits;
    }
    int up = ndigits > p && digits[p] >= '5';
    for (int i = 0; i < p; i++) {
        out[i] = digits[i];
    }
    int n = p;
    if (up) {
        int i = n - 1;
        while (i >= 0 && out[i] == '9') {
            out[i] = '0';
            i--;
        }
        if (i < 0) {
            /* every kept digit carried: 9.99 rounded to two is 10, one place up */
            memmove(out + 1, out, (size_t)n);
            out[0] = '1';
            n++;
            exp10++;
        } else {
            out[i] = (char)(out[i] + 1);
        }
    }
    while (n > 1 && out[n - 1] == '0') {
        n--;
    }
    *out_ndigits = n;
    *out_exp10 = exp10;
}

/* Whether `digits` × 10^exp10 reads back as `value`. `strtod` is correctly
 * rounded, so the test is the conversion the compiler itself would make. */
static int busty_round_trips(const char *digits, int ndigits, int exp10, double value, int is_f32) {
    char text[860];
    int n = 0;
    for (int i = 0; i < ndigits; i++) {
        text[n++] = digits[i];
    }
    n += snprintf(text + n, sizeof text - (size_t)n, "e%d", exp10 - (ndigits - 1));
    char *end = NULL;
    double back = strtod(text, &end);
    if (is_f32) {
        float a = (float)value;
        float b = (float)back;
        uint32_t ua, ub;
        memcpy(&ua, &a, sizeof ua);
        memcpy(&ub, &b, sizeof ub);
        return ua == ub;
    }
    uint64_t ua, ub;
    memcpy(&ua, &value, sizeof ua);
    memcpy(&ub, &back, sizeof ub);
    return ua == ub;
}

/* The shortest digit string that round-trips, as `digits` (no sign, no dot)
 * and `exp10`, the decimal exponent of the first digit: value is
 * digits[0].digits[1..] * 10^exp10. A shortest `1e20` is digits "1" with
 * exp10 20.
 *
 * The digits are the value's exact expansion rounded at one, two, three …
 * significant digits until the result reads back — the nearest form of that
 * length, and no shorter form round-trips when the nearest one does not. 9
 * digits suffice for an `f32` and 17 for an `f64`. */
static void busty_shortest_digits(double value, int is_f32, char *digits, int *ndigits, int *exp10) {
    char exact[840];
    int exact_len = 0;
    int exact_exp = 0;
    busty_exact_digits(value, exact, &exact_len, &exact_exp);
    int prec_max = is_f32 ? 9 : 17;
    char rounded[840];
    int n = 0;
    int e = 0;
    for (int p = 1; p <= prec_max; p++) {
        busty_round_digits(exact, exact_len, exact_exp, p, rounded, &n, &e);
        if (busty_round_trips(rounded, n, e, value, is_f32)) {
            break;
        }
    }
    memcpy(digits, rounded, (size_t)n);
    digits[n] = '\0';
    *ndigits = n;
    *exp10 = e;
}

/* Write the digits as a full decimal: `digits`, the point `exp10 + 1` places
 * from the left. `debug` appends `.0` when there is no fraction. Returns the
 * length written. */
static size_t busty_write_plain(const char *digits, int ndigits, int exp10, int debug, char *out) {
    size_t at = 0;
    int point = exp10 + 1; /* digits before the point; may be <= 0 or > ndigits */
    if (point <= 0) {
        out[at++] = '0';
        out[at++] = '.';
        for (int i = 0; i < -point; i++) {
            out[at++] = '0';
        }
        for (int i = 0; i < ndigits; i++) {
            out[at++] = digits[i];
        }
    } else if (point >= ndigits) {
        for (int i = 0; i < ndigits; i++) {
            out[at++] = digits[i];
        }
        for (int i = ndigits; i < point; i++) {
            out[at++] = '0';
        }
        if (debug) {
            out[at++] = '.';
            out[at++] = '0';
        }
    } else {
        for (int i = 0; i < point; i++) {
            out[at++] = digits[i];
        }
        out[at++] = '.';
        for (int i = point; i < ndigits; i++) {
            out[at++] = digits[i];
        }
    }
    return at;
}

/* Write a finite non-zero magnitude `value` (already absolute) in Debug's
 * shape: exponent form when exp10 >= 16 or exp10 <= -5. */
static size_t busty_write_debug(double value, int is_f32, char *out) {
    char digits[32];
    int ndigits = 0;
    int exp10 = 0;
    busty_shortest_digits(value, is_f32, digits, &ndigits, &exp10);
    if (exp10 >= 16 || exp10 <= -5) {
        size_t at = 0;
        out[at++] = digits[0];
        if (ndigits > 1) {
            out[at++] = '.';
            for (int i = 1; i < ndigits; i++) {
                out[at++] = digits[i];
            }
        }
        out[at++] = 'e';
        at += (size_t)snprintf(out + at, 16, "%d", exp10);
        return at;
    }
    return busty_write_plain(digits, ndigits, exp10, 1, out);
}

/* The buffer `sprintf`-style writers below fill, and the *only* block in this
 * file a caller sizes: its reader is codegen's `alloca [400 x i8]`, emitted at
 * four call sites for `{}` and `{:?}` of an `f64`/`f32` (`busty-codegen/src/lib.rs`,
 * the `busty_fmt_f64`/`f32` declarations). The bound is not the integer part
 * alone. A plain decimal of the largest finite double is 309 digits, but the
 * fraction side is longer: Display never uses an exponent, so the smallest
 * subnormal is written out as `0.` and 323 zeros and its digit — `{}` of
 * `-5e-324` is 327 bytes, the widest spelling either shape takes, and Debug adds
 * `.0` only to a whole number rather than widening a fraction. So the bound is
 * 328 including the NUL, and the headroom is 72 bytes. A caller that shrinks this
 * constant, or a writer that starts spelling a fraction out to more places than
 * it does today, is what breaks it: nothing in this file checks the length
 * against the block, because the length is the caller's. */
#define BUSTY_FLOAT_BUF 400

/* `f64` Display: the digits written plain, never an exponent. */
size_t busty_fmt_f64(const double *value, char *out) {
    double v = *value;
    if (isnan(v)) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    size_t at = 0;
    if (signbit(v)) {
        out[at++] = '-';
    }
    if (isinf(v)) {
        memcpy(out + at, "inf", 3);
        return at + 3;
    }
    double mag = signbit(v) ? -v : v;
    if (mag == 0.0) {
        out[at++] = '0';
        return at;
    }
    char digits[32];
    int ndigits = 0;
    int exp10 = 0;
    busty_shortest_digits(mag, 0, digits, &ndigits, &exp10);
    return at + busty_write_plain(digits, ndigits, exp10, 0, out + at);
}

/* `f64` Debug. */
size_t busty_fmt_f64_debug(const double *value, char *out) {
    double v = *value;
    if (isnan(v)) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    size_t at = 0;
    if (signbit(v)) {
        out[at++] = '-';
    }
    if (isinf(v)) {
        memcpy(out + at, "inf", 3);
        return at + 3;
    }
    double mag = signbit(v) ? -v : v;
    if (mag == 0.0) {
        out[at++] = '0';
        out[at++] = '.';
        out[at++] = '0';
        return at;
    }
    return at + busty_write_debug(mag, 0, out + at);
}

/* `f32` Display: shortest digits that round-trip as an `f32`, laid plain. */
size_t busty_fmt_f32(const float *value, char *out) {
    float v = *value;
    if (isnan(v)) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    size_t at = 0;
    if (signbit(v)) {
        out[at++] = '-';
    }
    if (isinf(v)) {
        memcpy(out + at, "inf", 3);
        return at + 3;
    }
    float mag = signbit(v) ? -v : v;
    if (mag == 0.0f) {
        out[at++] = '0';
        return at;
    }
    char digits[32];
    int ndigits = 0;
    int exp10 = 0;
    busty_shortest_digits((double)mag, 1, digits, &ndigits, &exp10);
    return at + busty_write_plain(digits, ndigits, exp10, 0, out + at);
}

/* `f32` Debug. */
size_t busty_fmt_f32_debug(const float *value, char *out) {
    float v = *value;
    if (isnan(v)) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    size_t at = 0;
    if (signbit(v)) {
        out[at++] = '-';
    }
    if (isinf(v)) {
        memcpy(out + at, "inf", 3);
        return at + 3;
    }
    float mag = signbit(v) ? -v : v;
    if (mag == 0.0f) {
        out[at++] = '0';
        out[at++] = '.';
        out[at++] = '0';
        return at;
    }
    return at + busty_write_debug((double)mag, 1, out + at);
}

/* ------------------------------------------------------- format specifiers */

/* One placeholder's flags, laid by the compiler for the leaves below: the same
 * eleven fields for every type, so a caller builds one record per placeholder
 * and each leaf reads only the fields its type can use.
 *
 * `width` and `precision` are counts, or -1 when the format string named
 * neither. `fill` is the pad byte, read only when `width` is set. `align` is 0
 * when the format named none and then the type picks the default (right for
 * numbers, left for text), or 1 for `<`, 2 for `>`, 3 for `^`. `sign` is 1 for
 * `+` and 2 for ` ` (a space where a sign would be). `alt` is the `#` flag,
 * which adds `0x`/`0o`/`0b` to a radix other than ten. `radix` is 10 unless the
 * placeholder named `x`, `X`, `b` or `o`. `upper` uppercases the digits above
 * nine and an exponent's `e`. `exp` selects exponent form for a float, `debug`
 * the `?` rendering. */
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

/* The room a number's own digits take when the format names no precision: the
 * 309 of a finite double's integer part, plenty of fraction, a point. A
 * precision the format does name sizes the body itself, so no precision is
 * silently dropped — rustc caps one at `u16::MAX` when it reads the format
 * string, and this build reads the same strings. */
#define BUSTY_SPEC_DIGITS 800

/* How many characters `text` holds: a byte that is not a continuation byte
 * starts one. */
static size_t busty_utf8_len(const char *text, size_t len) {
    size_t count = 0;
    for (size_t i = 0; i < len; i++) {
        if (((unsigned char)text[i] & 0xC0) != 0x80) {
            count++;
        }
    }
    return count;
}

/* The byte at which the `n`th character of `text` starts, or `len` when the
 * text holds fewer than that many. A precision spec truncates a string on a
 * character boundary, as rustc's does. */
static size_t busty_utf8_at(const char *text, size_t len, size_t n) {
    size_t seen = 0;
    for (size_t i = 0; i < len; i++) {
        if (((unsigned char)text[i] & 0xC0) != 0x80) {
            if (seen == n) {
                return i;
            }
            seen++;
        }
    }
    return len;
}

/* Lay `prefix` + `body` out at the placeholder's width and answer the block
 * holding it, with its length in `*out_len`. Padding is `spec->fill` (a space
 * unless the format said otherwise) on the side `spec->align` names, or on the
 * side `default_right` names when the format named none.
 *
 * The `0` flag is sign-aware and belongs to numbers only (`numeric`): it puts
 * zeros between the prefix and the body, and it outranks an alignment the
 * format did name — rustc prints `-0000005` for `{:08}` and for `{:>08}` alike.
 * A *fill* of `'0'` with an alignment is a different thing and does not reach
 * this branch: `{:0>5}` of -1 pads as text and spells `000-1`.
 *
 * An answer is always a fresh block; the caller appends it and frees it. */
static char *busty_spec_pad(
    const char *prefix,
    size_t prefix_len,
    const char *body,
    size_t body_len,
    size_t columns,
    const busty_spec *spec,
    int default_right,
    int numeric,
    size_t *out_len
) {
    size_t total = prefix_len + body_len;
    /* The width counts columns, not bytes: rustc's `pad` measures a string in
     * characters, so a two-byte character is one column. A number's columns are
     * its bytes, and its caller says so. */
    size_t filled = columns;
    size_t width = spec->width > 0 ? (size_t)spec->width : 0;
    char *out = NULL;
    if (width <= filled) {
        out = (char *)busty_std_alloc(total);
        memcpy(out, prefix, prefix_len);
        memcpy(out + prefix_len, body, body_len);
        *out_len = total;
        return out;
    }
    size_t pad = width - filled;
    out = (char *)busty_std_alloc(total + pad);
    size_t at = 0;
    if (numeric && spec->zero) {
        memcpy(out, prefix, prefix_len);
        at = prefix_len;
        memset(out + at, '0', pad);
        at += pad;
        memcpy(out + at, body, body_len);
        at += body_len;
        *out_len = at;
        return out;
    }
    int align = spec->align != 0 ? spec->align : (default_right ? 2 : 1);
    char fill = (char)spec->fill;
    size_t before = align == 1 ? 0 : align == 2 ? pad : pad / 2;
    size_t after = pad - before;
    memset(out + at, fill, before);
    at += before;
    memcpy(out + at, prefix, prefix_len);
    at += prefix_len;
    memcpy(out + at, body, body_len);
    at += body_len;
    memset(out + at, fill, after);
    at += after;
    *out_len = at;
    return out;
}

/* The digits of `magnitude` in the placeholder's radix, uppercase past nine
 * when the format asked, written into `digits` from its end: the answer is the
 * first digit. `digits` must hold 65 bytes, binary `u64::MAX` being 64. */
static const char *busty_spec_digits(uint64_t magnitude, const busty_spec *spec, char *digits, size_t *ndigits) {
    int radix = spec->radix == 0 ? 10 : spec->radix;
    char *at = digits + 72;
    if (magnitude == 0) {
        *--at = '0';
    }
    while (magnitude != 0) {
        unsigned digit = (unsigned)(magnitude % (uint64_t)radix);
        *--at = (char)(digit < 10 ? '0' + digit : (spec->upper ? 'A' : 'a') + (digit - 10));
        magnitude /= (uint64_t)radix;
    }
    *ndigits = (size_t)(digits + 72 - at);
    return at;
}

/* A whole number in exponent form: the significant digits of `magnitude`, kept
 * to `precision` fraction digits and rounded half-to-even into the exponent, then
 * `e` and the decimal exponent with no sign and no leading zeros (`1.234e3`,
 * `7e0`, `1e2` for `{:.0e}` of 99). rustc implements `LowerExp` for every integer
 * width through one routine, and this is its rule: `{:.0e}` of 15 is `2e1` and of
 * 25 is `2e1` — the tie goes to the even digit — while a carry out of `99` turns
 * the digits into `1` and raises the exponent, it does not widen the mantissa.
 *
 * A radix other than ten never reaches here: `{:x}` and `{:e}` cannot be written
 * together, and radix is ten for every exponent form rustc spells. */
static const char *busty_spec_integer_exp(uint64_t magnitude, int negative, const busty_spec *spec, size_t *out_len) {
    /* The mantissa is the format's to size, not this function's. A precision
     * names how many digits follow the point, rustc reads one up to `u16::MAX`,
     * and `{:.22e}` of 7 is twenty-two zeros and the `e` — so the room comes
     * from the spec, exactly as `busty_spec_float` sizes its body. Two arrays
     * sized by a constant the caller could exceed are what made `{:.40e}` print
     * `7.000…0007.0000000e0` from a smashed frame and `{:.22e}` abort: a wrong
     * value and an out-of-bounds write in one, on the surface where a green gate
     * cannot see either. */
    size_t room = spec->precision > 0 ? (size_t)spec->precision + 48 : 64;
    char *buffer = (char *)busty_std_alloc(room * 2);
    char *digits = buffer;
    char *body = buffer + room;
    size_t ndigits = 0;
    if (magnitude == 0) {
        digits[ndigits++] = '0';
    } else {
        char reversed[24];
        size_t n = 0;
        uint64_t m = magnitude;
        while (m != 0) {
            reversed[n++] = (char)('0' + (int)(m % 10));
            m /= 10;
        }
        for (size_t i = 0; i < n; i++) {
            digits[i] = reversed[n - 1 - i];
        }
        ndigits = n;
    }
    int exp10 = (int)ndigits - 1;
    int precision = spec->precision;
    if (precision >= 0) {
        size_t keep = (size_t)precision + 1;
        if (ndigits > keep) {
            char next = digits[keep];
            int rest = 0;
            for (size_t i = keep + 1; i < ndigits; i++) {
                if (digits[i] != '0') {
                    rest = 1;
                    break;
                }
            }
            int round_up = 0;
            if (next > '5') {
                round_up = 1;
            } else if (next == '5') {
                round_up = rest || (((digits[keep - 1] - '0') % 2) != 0);
            }
            ndigits = keep;
            if (round_up) {
                size_t i = keep;
                int carried = 1;
                while (i > 0) {
                    i--;
                    if (digits[i] == '9') {
                        digits[i] = '0';
                    } else {
                        digits[i]++;
                        carried = 0;
                        break;
                    }
                }
                if (carried) {
                    /* The mantissa's leading digit carried: one more power of ten,
                     * and the last kept digit falls off — `{:.0e}` of 99 is `1e2`. */
                    for (size_t j = keep - 1; j > 0; j--) {
                        digits[j] = digits[j - 1];
                    }
                    digits[0] = '1';
                    exp10 += 1;
                }
            }
        } else {
            while (ndigits < keep) {
                digits[ndigits++] = '0';
            }
        }
    } else {
        /* No precision: the shortest mantissa. rustc prints 10 as `1e1` and 1230
         * as `1.23e3`, so a trailing zero is not a significant digit; `0` keeps
         * its one digit and reads `0e0`. */
        while (ndigits > 1 && digits[ndigits - 1] == '0') {
            ndigits--;
        }
    }
    size_t at = 0;
    body[at++] = digits[0];
    if (ndigits > 1) {
        body[at++] = '.';
        for (size_t i = 1; i < ndigits; i++) {
            body[at++] = digits[i];
        }
    }
    body[at++] = spec->upper ? 'E' : 'e';
    at += (size_t)snprintf(body + at, 16, "%d", exp10);
    char prefix[2];
    size_t prefix_len = 0;
    if (negative) {
        prefix[prefix_len++] = '-';
    } else if (spec->sign == 1) {
        prefix[prefix_len++] = '+';
    }
    const char *answer = busty_spec_pad(prefix, prefix_len, body, at, prefix_len + at, spec, 1, 1, out_len);
    free(buffer);
    return answer;
}

/* A whole number at the placeholder's flags: `magnitude` with `negative` its
 * sign. A radix other than ten is printed as an unsigned value — rustc's
 * `LowerHex` on a signed integer writes the type's two's complement — so a
 * caller passing one passes `negative` clear and the value already read at the
 * type's own width. */
static const char *busty_spec_integer(uint64_t magnitude, int negative, const busty_spec *spec, size_t *out_len) {
    if (spec->exp && (spec->radix == 0 || spec->radix == 10)) {
        return busty_spec_integer_exp(magnitude, negative, spec, out_len);
    }
    char digits[72];
    size_t ndigits = 0;
    const char *body = busty_spec_digits(magnitude, spec, digits, &ndigits);
    /* `-` or `+`, then `0x`/`0o`/`0b` when `#` named a radix: exactly three bytes
     * at `{:#x}` of a value that takes a sign, which is the worst case and fills
     * the block. It stays safe because the prefix's length is two literals plus
     * one sign, all decided here; what would break it is a fourth prefix byte —
     * a `0b`/`0o`/`0x` widened to a word, or a sign written separately from the
     * radix — and nothing else in the function writes `prefix`. */
    char prefix[3];
    size_t prefix_len = 0;
    if (negative) {
        prefix[prefix_len++] = '-';
    } else if (spec->sign == 1) {
        prefix[prefix_len++] = '+';
    }
    if (spec->alt && spec->radix != 0 && spec->radix != 10) {
        /* The prefix is lowercase whatever the digits' case: rustc writes
         * `{:#X}` of 255 as `0xFF`. */
        prefix[prefix_len++] = '0';
        prefix[prefix_len++] = spec->radix == 16 ? 'x' : spec->radix == 2 ? 'b' : 'o';
    }
    return busty_spec_pad(prefix, prefix_len, body, ndigits, prefix_len + ndigits, spec, 1, 1, out_len);
}

/* `i64` at a placeholder's flags. Precision does not reach an integer: rustc's
 * `pad_integral` has no use for it, so `{:.2}` on 5 is `5`.
 *
 * A radix other than ten prints the value's two's complement at the type's own
 * width — `{:x}` of -1 is `ffffffff` as an `i32` and `ffffffffffffffff` as an
 * `i64` — which is what rustc's `LowerHex` writes, and the reason `bits` is in
 * the record. Doing it here rather than asking the caller to zero-extend keeps
 * a plumbing mistake from becoming a silent miscompile. */
const char *busty_fmt_i64_spec(int64_t value, size_t *out_len, const busty_spec *spec) {
    if (spec->radix != 0 && spec->radix != 10) {
        int bits = spec->bits > 0 && spec->bits < 64 ? spec->bits : 64;
        uint64_t mask = bits == 64 ? ~(uint64_t)0 : (((uint64_t)1 << bits) - 1);
        return busty_spec_integer((uint64_t)value & mask, 0, spec, out_len);
    }
    if (value < 0) {
        return busty_spec_integer((uint64_t)0 - (uint64_t)value, 1, spec, out_len);
    }
    return busty_spec_integer((uint64_t)value, 0, spec, out_len);
}

/* `u64` at a placeholder's flags. */
const char *busty_fmt_u64_spec(uint64_t value, size_t *out_len, const busty_spec *spec) {
    return busty_spec_integer(value, 0, spec, out_len);
}

/* The body of a finite, non-negative float at the placeholder's flags: the
 * shortest digits that read back when no precision is named, or exactly
 * `precision` fraction digits when one is (`snprintf` rounds correctly for the
 * binary value, which is the rounding rustc's own algorithm does), in exponent
 * form when `spec->exp` is set and plain otherwise. `debug` appends `.0` to a
 * whole number and takes exponent form past a decimal exponent of 15, which is
 * the shape `{:?}` has. */
static size_t busty_spec_float_body(double mag, int is_f32, const busty_spec *spec, int debug, char *out, size_t room) {
    int precision = spec->precision;
    if (spec->exp) {
        char letter = spec->upper ? 'E' : 'e';
        size_t at = 0;
        if (precision >= 0) {
            int written = snprintf(out, room, "%.*e", precision, mag);
            at = written < 0 ? 0 : (size_t)written;
        } else {
            char digits[32];
            int ndigits = 0;
            int exp10 = 0;
            busty_shortest_digits(mag, is_f32, digits, &ndigits, &exp10);
            out[at++] = digits[0];
            if (ndigits > 1) {
                out[at++] = '.';
                for (int i = 1; i < ndigits; i++) {
                    out[at++] = digits[i];
                }
            }
            out[at++] = letter;
            at += (size_t)snprintf(out + at, 16, "%d", exp10);
            return at;
        }
        /* `snprintf` writes `1.23e+04`; rustc writes `1.23e4` — no sign on a
         * non-negative exponent, no leading zeros. */
        char *mark = strchr(out, 'e');
        if (mark != NULL) {
            int exp = atoi(mark + 1);
            char *to = mark;
            *to++ = letter;
            if (exp < 0) {
                *to++ = '-';
                exp = -exp;
            }
            to += (size_t)snprintf(to, 16, "%d", exp);
            at = (size_t)(to - out);
        }
        return at;
    }
    if (precision >= 0) {
        int written = snprintf(out, room, "%.*f", precision, mag);
        return written < 0 ? 0 : (size_t)written;
    }
    char digits[32];
    int ndigits = 0;
    int exp10 = 0;
    busty_shortest_digits(mag, is_f32, digits, &ndigits, &exp10);
    if (debug) {
        return busty_write_debug(mag, is_f32, out);
    }
    return busty_write_plain(digits, ndigits, exp10, 0, out);
}

/* A float at the placeholder's flags, `value` already absolute: the sign and
 * the `NaN`/`inf` spellings first, then the digits, then the padding. */
static const char *busty_spec_float(double value, int is_f32, const busty_spec *spec, size_t *out_len) {
    /* One more digit than the precision asks for, and the 309 an integer part
     * can take, and a point, an exponent and a sign. */
    size_t room = spec->precision > 0 ? (size_t)spec->precision + 340 : BUSTY_SPEC_DIGITS;
    char *body = (char *)busty_std_alloc(room);
    if (isnan(value)) {
        memcpy(body, "NaN", 3);
        const char *answer = busty_spec_pad("", 0, body, 3, 3, spec, 1, 1, out_len);
        free(body);
        return answer;
    }
    char prefix[1];
    size_t prefix_len = 0;
    if (signbit(value)) {
        prefix[prefix_len++] = '-';
    } else if (spec->sign == 1) {
        prefix[prefix_len++] = '+';
    }
    if (isinf(value)) {
        memcpy(body, "inf", 3);
        const char *answer = busty_spec_pad(prefix, prefix_len, body, 3, prefix_len + 3, spec, 1, 1, out_len);
        free(body);
        return answer;
    }
    size_t body_len = busty_spec_float_body(signbit(value) ? -value : value, is_f32, spec, spec->debug, body, room);
    const char *answer = busty_spec_pad(prefix, prefix_len, body, body_len, prefix_len + body_len, spec, 1, 1, out_len);
    free(body);
    return answer;
}

/* `f64` at a placeholder's flags. */
const char *busty_fmt_f64_spec(const double *value, size_t *out_len, const busty_spec *spec) {
    return busty_spec_float(*value, 0, spec, out_len);
}

/* `f32` at a placeholder's flags. */
const char *busty_fmt_f32_spec(const float *value, size_t *out_len, const busty_spec *spec) {
    return busty_spec_float((double)*value, 1, spec, out_len);
}

/* The scalar values `{:?}` of a `str` escapes, as inclusive (start, end) pairs
 * in order — rustc's `char::escape_debug` in its string context, where a
 * grapheme-extended character (`U+0301`, the accent in `"e\u{301}"`) is escaped
 * too. Taken from rustc 1.99.0 itself: every scalar value was formatted and
 * compared against its raw form, and the 910 runs that came back escaped are
 * this table. A character it does not name is printed as its own bytes, which
 * is why `é` and `日` stay as they are. */
static const uint32_t BUSTY_ESCAPED_RANGES[] = {
    0, 31, 34, 34, 92, 92, 127, 160, 173, 173, 768, 879, 888, 889, 896, 899, 907, 907, 909,
    909, 930, 930, 1155, 1161, 1328, 1328, 1367, 1368, 1419, 1420, 1424, 1469, 1471, 1471,
    1473, 1474, 1476, 1477, 1479, 1487, 1515, 1518, 1525, 1541, 1552, 1562, 1564, 1564,
    1611, 1631, 1648, 1648, 1750, 1757, 1759, 1764, 1767, 1768, 1770, 1773, 1806, 1807,
    1809, 1809, 1840, 1868, 1958, 1968, 1970, 1983, 2027, 2035, 2043, 2045, 2070, 2073,
    2075, 2083, 2085, 2087, 2089, 2095, 2111, 2111, 2137, 2141, 2143, 2143, 2155, 2159,
    2192, 2207, 2250, 2306, 2362, 2362, 2364, 2364, 2369, 2376, 2381, 2381, 2385, 2391,
    2402, 2403, 2433, 2433, 2436, 2436, 2445, 2446, 2449, 2450, 2473, 2473, 2481, 2481,
    2483, 2485, 2490, 2492, 2494, 2494, 2497, 2502, 2505, 2506, 2509, 2509, 2511, 2523,
    2526, 2526, 2530, 2533, 2558, 2562, 2564, 2564, 2571, 2574, 2577, 2578, 2601, 2601,
    2609, 2609, 2612, 2612, 2615, 2615, 2618, 2621, 2625, 2648, 2653, 2653, 2655, 2661,
    2672, 2673, 2677, 2677, 2679, 2690, 2692, 2692, 2702, 2702, 2706, 2706, 2729, 2729,
    2737, 2737, 2740, 2740, 2746, 2748, 2753, 2760, 2762, 2762, 2765, 2767, 2769, 2783,
    2786, 2789, 2802, 2808, 2810, 2817, 2820, 2820, 2829, 2830, 2833, 2834, 2857, 2857,
    2865, 2865, 2868, 2868, 2874, 2876, 2878, 2879, 2881, 2886, 2889, 2890, 2893, 2907,
    2910, 2910, 2914, 2917, 2936, 2946, 2948, 2948, 2955, 2957, 2961, 2961, 2966, 2968,
    2971, 2971, 2973, 2973, 2976, 2978, 2981, 2983, 2987, 2989, 3002, 3006, 3008, 3008,
    3011, 3013, 3017, 3017, 3021, 3023, 3025, 3045, 3067, 3072, 3076, 3076, 3085, 3085,
    3089, 3089, 3113, 3113, 3130, 3132, 3134, 3136, 3141, 3159, 3163, 3163, 3166, 3167,
    3170, 3173, 3184, 3190, 3201, 3201, 3213, 3213, 3217, 3217, 3241, 3241, 3252, 3252,
    3258, 3260, 3263, 3264, 3266, 3266, 3269, 3291, 3295, 3295, 3298, 3301, 3312, 3312,
    3316, 3329, 3341, 3341, 3345, 3345, 3387, 3388, 3390, 3390, 3393, 3397, 3401, 3401,
    3405, 3405, 3408, 3411, 3415, 3415, 3426, 3429, 3456, 3457, 3460, 3460, 3479, 3481,
    3506, 3506, 3516, 3516, 3518, 3519, 3527, 3535, 3538, 3543, 3551, 3557, 3568, 3569,
    3573, 3584, 3633, 3633, 3636, 3646, 3655, 3662, 3676, 3712, 3715, 3715, 3717, 3717,
    3723, 3723, 3748, 3748, 3750, 3750, 3761, 3761, 3764, 3772, 3774, 3775, 3781, 3781,
    3783, 3791, 3802, 3803, 3808, 3839, 3864, 3865, 3893, 3893, 3895, 3895, 3897, 3897,
    3912, 3912, 3949, 3966, 3968, 3972, 3974, 3975, 3981, 4029, 4038, 4038, 4045, 4045,
    4059, 4095, 4141, 4144, 4146, 4151, 4153, 4154, 4157, 4158, 4184, 4185, 4190, 4192,
    4209, 4212, 4226, 4226, 4229, 4230, 4237, 4237, 4253, 4253, 4294, 4294, 4296, 4300,
    4302, 4303, 4447, 4448, 4681, 4681, 4686, 4687, 4695, 4695, 4697, 4697, 4702, 4703,
    4745, 4745, 4750, 4751, 4785, 4785, 4790, 4791, 4799, 4799, 4801, 4801, 4806, 4807,
    4823, 4823, 4881, 4881, 4886, 4887, 4955, 4959, 4989, 4991, 5018, 5023, 5110, 5111,
    5118, 5119, 5760, 5760, 5789, 5791, 5881, 5887, 5906, 5918, 5938, 5940, 5943, 5951,
    5970, 5983, 5997, 5997, 6001, 6015, 6068, 6069, 6071, 6077, 6086, 6086, 6089, 6099,
    6109, 6111, 6122, 6127, 6138, 6143, 6155, 6159, 6170, 6175, 6265, 6271, 6277, 6278,
    6313, 6313, 6315, 6319, 6390, 6399, 6431, 6434, 6439, 6440, 6444, 6447, 6450, 6450,
    6457, 6463, 6465, 6467, 6510, 6511, 6517, 6527, 6572, 6575, 6602, 6607, 6619, 6621,
    6679, 6680, 6683, 6685, 6742, 6742, 6744, 6752, 6754, 6754, 6757, 6764, 6771, 6783,
    6794, 6799, 6810, 6815, 6830, 6915, 6964, 6973, 6978, 6980, 6989, 6989, 7019, 7027,
    7040, 7041, 7074, 7077, 7080, 7085, 7142, 7142, 7144, 7145, 7149, 7149, 7151, 7163,
    7212, 7219, 7222, 7226, 7242, 7244, 7307, 7311, 7355, 7356, 7368, 7378, 7380, 7392,
    7394, 7400, 7405, 7405, 7412, 7412, 7416, 7417, 7419, 7423, 7616, 7679, 7958, 7959,
    7966, 7967, 8006, 8007, 8014, 8015, 8024, 8024, 8026, 8026, 8028, 8028, 8030, 8030,
    8062, 8063, 8117, 8117, 8133, 8133, 8148, 8149, 8156, 8156, 8176, 8177, 8181, 8181,
    8191, 8207, 8232, 8239, 8287, 8303, 8306, 8307, 8335, 8335, 8349, 8351, 8386, 8447,
    8588, 8591, 9258, 9279, 9291, 9311, 11124, 11125, 11503, 11505, 11508, 11512, 11558,
    11558, 11560, 11564, 11566, 11567, 11624, 11630, 11633, 11647, 11671, 11679, 11687,
    11687, 11695, 11695, 11703, 11703, 11711, 11711, 11719, 11719, 11727, 11727, 11735,
    11735, 11743, 11775, 11870, 11903, 11930, 11930, 12020, 12031, 12246, 12271, 12288,
    12288, 12330, 12335, 12352, 12352, 12439, 12442, 12544, 12548, 12592, 12592, 12644,
    12644, 12687, 12687, 12774, 12782, 12831, 12831, 42125, 42127, 42183, 42191, 42540,
    42559, 42607, 42610, 42612, 42621, 42654, 42655, 42736, 42737, 42744, 42751, 42973,
    42992, 43010, 43010, 43014, 43014, 43019, 43019, 43045, 43046, 43052, 43055, 43066,
    43071, 43128, 43135, 43204, 43213, 43226, 43249, 43263, 43263, 43302, 43309, 43335,
    43345, 43347, 43358, 43389, 43394, 43443, 43443, 43446, 43449, 43452, 43453, 43456,
    43456, 43470, 43470, 43482, 43485, 43493, 43493, 43519, 43519, 43561, 43566, 43569,
    43570, 43573, 43583, 43587, 43587, 43596, 43596, 43598, 43599, 43610, 43611, 43644,
    43644, 43696, 43696, 43698, 43700, 43703, 43704, 43710, 43711, 43713, 43713, 43715,
    43738, 43756, 43757, 43766, 43776, 43783, 43784, 43791, 43792, 43799, 43807, 43815,
    43815, 43823, 43823, 43884, 43887, 44005, 44005, 44008, 44008, 44013, 44015, 44026,
    44031, 55204, 55215, 55239, 55242, 55292, 63743, 64110, 64111, 64218, 64255, 64263,
    64274, 64280, 64284, 64286, 64286, 64311, 64311, 64317, 64317, 64319, 64319, 64322,
    64322, 64325, 64325, 64976, 65007, 65024, 65039, 65050, 65071, 65107, 65107, 65127,
    65127, 65132, 65135, 65141, 65141, 65277, 65280, 65440, 65440, 65471, 65473, 65480,
    65481, 65488, 65489, 65496, 65497, 65501, 65503, 65511, 65511, 65519, 65531, 65534,
    65535, 65548, 65548, 65575, 65575, 65595, 65595, 65598, 65598, 65614, 65615, 65630,
    65663, 65787, 65791, 65795, 65798, 65844, 65846, 65935, 65935, 65949, 65951, 65953,
    65999, 66045, 66175, 66205, 66207, 66257, 66272, 66300, 66303, 66340, 66348, 66379,
    66383, 66422, 66431, 66462, 66462, 66500, 66503, 66518, 66559, 66718, 66719, 66730,
    66735, 66772, 66775, 66812, 66815, 66856, 66863, 66916, 66926, 66939, 66939, 66955,
    66955, 66963, 66963, 66966, 66966, 66978, 66978, 66994, 66994, 67002, 67002, 67005,
    67007, 67060, 67071, 67383, 67391, 67414, 67423, 67432, 67455, 67462, 67462, 67505,
    67505, 67515, 67583, 67590, 67591, 67593, 67593, 67638, 67638, 67641, 67643, 67645,
    67646, 67670, 67670, 67743, 67750, 67760, 67807, 67827, 67827, 67830, 67834, 67868,
    67870, 67898, 67902, 67930, 67967, 68024, 68027, 68048, 68049, 68097, 68111, 68116,
    68116, 68120, 68120, 68150, 68159, 68169, 68175, 68185, 68191, 68256, 68287, 68325,
    68330, 68343, 68351, 68406, 68408, 68438, 68439, 68467, 68471, 68498, 68504, 68509,
    68520, 68528, 68607, 68681, 68735, 68787, 68799, 68851, 68857, 68900, 68911, 68922,
    68927, 68966, 68973, 68998, 69005, 69008, 69215, 69247, 69247, 69290, 69292, 69294,
    69295, 69298, 69313, 69320, 69327, 69337, 69375, 69416, 69423, 69446, 69456, 69466,
    69487, 69506, 69509, 69514, 69551, 69580, 69599, 69623, 69631, 69633, 69633, 69688,
    69702, 69710, 69713, 69744, 69744, 69747, 69748, 69750, 69761, 69811, 69814, 69817,
    69818, 69821, 69821, 69826, 69839, 69865, 69871, 69882, 69890, 69927, 69931, 69933,
    69941, 69960, 69967, 70003, 70003, 70007, 70017, 70070, 70078, 70080, 70080, 70089,
    70092, 70095, 70095, 70112, 70112, 70133, 70143, 70162, 70162, 70191, 70193, 70196,
    70199, 70206, 70206, 70209, 70271, 70279, 70279, 70281, 70281, 70286, 70286, 70302,
    70302, 70314, 70319, 70367, 70367, 70371, 70383, 70394, 70401, 70404, 70404, 70413,
    70414, 70417, 70418, 70441, 70441, 70449, 70449, 70452, 70452, 70458, 70460, 70462,
    70462, 70464, 70464, 70469, 70470, 70473, 70474, 70477, 70479, 70481, 70492, 70500,
    70527, 70538, 70538, 70540, 70541, 70543, 70543, 70582, 70582, 70584, 70584, 70587,
    70601, 70603, 70603, 70606, 70608, 70610, 70610, 70614, 70614, 70617, 70655, 70712,
    70719, 70722, 70724, 70726, 70726, 70748, 70748, 70750, 70750, 70754, 70783, 70832,
    70832, 70835, 70840, 70842, 70842, 70845, 70845, 70847, 70848, 70850, 70851, 70856,
    70863, 70874, 71039, 71087, 71087, 71090, 71095, 71100, 71101, 71103, 71104, 71132,
    71167, 71219, 71226, 71229, 71229, 71231, 71232, 71237, 71247, 71258, 71263, 71277,
    71295, 71339, 71339, 71341, 71341, 71344, 71351, 71354, 71359, 71370, 71375, 71396,
    71423, 71451, 71453, 71455, 71455, 71458, 71461, 71463, 71471, 71495, 71679, 71727,
    71735, 71737, 71738, 71740, 71839, 71923, 71934, 71943, 71944, 71946, 71947, 71956,
    71956, 71959, 71959, 71984, 71984, 71990, 71990, 71993, 71998, 72003, 72003, 72007,
    72015, 72026, 72095, 72104, 72105, 72148, 72155, 72160, 72160, 72165, 72191, 72193,
    72202, 72243, 72248, 72251, 72254, 72263, 72271, 72273, 72278, 72281, 72283, 72330,
    72342, 72344, 72345, 72355, 72367, 72441, 72447, 72458, 72544, 72546, 72548, 72550,
    72550, 72552, 72639, 72674, 72687, 72698, 72703, 72713, 72713, 72752, 72765, 72767,
    72767, 72774, 72783, 72813, 72815, 72848, 72872, 72874, 72880, 72882, 72883, 72885,
    72959, 72967, 72967, 72970, 72970, 73009, 73029, 73031, 73039, 73050, 73055, 73062,
    73062, 73065, 73065, 73103, 73106, 73109, 73109, 73111, 73111, 73113, 73119, 73130,
    73135, 73180, 73183, 73194, 73439, 73459, 73460, 73465, 73473, 73489, 73489, 73526,
    73533, 73536, 73538, 73562, 73647, 73649, 73663, 73714, 73726, 74650, 74751, 74863,
    74863, 74869, 74879, 75076, 77711, 77811, 77823, 78896, 78912, 78919, 78943, 82939,
    82943, 83527, 90367, 90398, 90409, 90413, 90415, 90426, 92159, 92729, 92735, 92767,
    92767, 92778, 92781, 92863, 92863, 92874, 92879, 92910, 92916, 92918, 92927, 92976,
    92982, 92998, 93007, 93018, 93018, 93026, 93026, 93048, 93052, 93072, 93503, 93562,
    93759, 93851, 93855, 93881, 93882, 93908, 93951, 94027, 94031, 94088, 94098, 94112,
    94175, 94180, 94193, 94199, 94207, 101590, 101630, 101663, 101759, 101875, 110575,
    110580, 110580, 110588, 110588, 110591, 110591, 110883, 110897, 110899, 110927, 110931,
    110932, 110934, 110947, 110952, 110959, 111356, 113663, 113771, 113775, 113789, 113791,
    113801, 113807, 113818, 113819, 113821, 113822, 113824, 117759, 118013, 118015, 118452,
    118457, 118481, 118495, 118513, 118607, 118724, 118783, 119030, 119039, 119079, 119080,
    119141, 119145, 119149, 119170, 119173, 119179, 119210, 119213, 119275, 119295, 119362,
    119364, 119366, 119487, 119508, 119519, 119540, 119551, 119639, 119647, 119673, 119807,
    119893, 119893, 119965, 119965, 119968, 119969, 119971, 119972, 119975, 119976, 119981,
    119981, 119994, 119994, 119996, 119996, 120004, 120004, 120070, 120070, 120075, 120076,
    120085, 120085, 120093, 120093, 120122, 120122, 120127, 120127, 120133, 120133, 120135,
    120137, 120145, 120145, 120486, 120487, 120780, 120781, 121344, 121398, 121403, 121452,
    121461, 121461, 121476, 121476, 121484, 122623, 122655, 122660, 122667, 122927, 122990,
    123135, 123181, 123190, 123198, 123199, 123210, 123213, 123216, 123535, 123566, 123583,
    123628, 123631, 123642, 123646, 123648, 124111, 124140, 124143, 124154, 124367, 124398,
    124399, 124411, 124414, 124416, 124607, 124639, 124639, 124643, 124643, 124646, 124646,
    124654, 124655, 124661, 124669, 124672, 124895, 124903, 124903, 124908, 124908, 124911,
    124911, 124927, 124927, 125125, 125126, 125136, 125183, 125252, 125258, 125260, 125263,
    125274, 125277, 125280, 126064, 126133, 126208, 126270, 126463, 126468, 126468, 126496,
    126496, 126499, 126499, 126501, 126502, 126504, 126504, 126515, 126515, 126520, 126520,
    126522, 126522, 126524, 126529, 126531, 126534, 126536, 126536, 126538, 126538, 126540,
    126540, 126544, 126544, 126547, 126547, 126549, 126550, 126552, 126552, 126554, 126554,
    126556, 126556, 126558, 126558, 126560, 126560, 126563, 126563, 126565, 126566, 126571,
    126571, 126579, 126579, 126584, 126584, 126589, 126589, 126591, 126591, 126602, 126602,
    126620, 126624, 126628, 126628, 126634, 126634, 126652, 126703, 126706, 126975, 127020,
    127023, 127124, 127135, 127151, 127152, 127168, 127168, 127184, 127184, 127222, 127231,
    127406, 127461, 127491, 127503, 127548, 127551, 127561, 127567, 127570, 127583, 127590,
    127743, 128729, 128731, 128749, 128751, 128765, 128767, 128986, 128991, 129004, 129007,
    129009, 129023, 129036, 129039, 129096, 129103, 129114, 129119, 129160, 129167, 129198,
    129199, 129212, 129215, 129218, 129231, 129241, 129279, 129624, 129631, 129646, 129647,
    129661, 129663, 129675, 129677, 129735, 129735, 129737, 129740, 129757, 129758, 129771,
    129774, 129785, 129791, 129939, 129939, 130043, 131071, 173792, 173823, 178206, 178207,
    183982, 183983, 191457, 191471, 192094, 194559, 195102, 196607, 201547, 201551, 210042,
    1114111,
};

/* Whether rustc escapes `code`. */
static int busty_escaped(uint32_t code) {
    size_t count = sizeof BUSTY_ESCAPED_RANGES / sizeof BUSTY_ESCAPED_RANGES[0] / 2;
    size_t lo = 0;
    size_t hi = count;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        uint32_t start = BUSTY_ESCAPED_RANGES[mid * 2];
        uint32_t stop = BUSTY_ESCAPED_RANGES[mid * 2 + 1];
        if (code < start) {
            hi = mid;
        } else if (code > stop) {
            lo = mid + 1;
        } else {
            return 1;
        }
    }
    return 0;
}

/* The grapheme-extended scalars, as inclusive (start, end) pairs in order.
 * rustc escapes one wherever it sits when the text is written with `{:?}` and
 * only as a text's first scalar under `str::escape_debug`, so this is the set
 * that separates the two — from rustc 1.99.0 itself: every scalar value was put
 * second in a one-character text and asked for its `escape_debug`, and the 1,870
 * values that came back escaped there but printed raw behind a leading `a` are
 * these runs. */
static const uint32_t BUSTY_GRAPHEME_EXTENDED[] = {
    768, 846, 848, 879, 1155, 1161, 1425, 1469, 1471, 1471, 1473, 1474, 1476, 1477, 1479, 1479,
    1552, 1562, 1611, 1631, 1648, 1648, 1750, 1756, 1759, 1764, 1767, 1768, 1770, 1773,
    1809, 1809, 1840, 1866, 1958, 1968, 2027, 2035, 2045, 2045, 2070, 2073, 2075, 2083,
    2085, 2087, 2089, 2093, 2137, 2139, 2199, 2207, 2250, 2273, 2275, 2306, 2362, 2362,
    2364, 2364, 2369, 2376, 2381, 2381, 2385, 2391, 2402, 2403, 2433, 2433, 2492, 2492,
    2494, 2494, 2497, 2500, 2509, 2509, 2519, 2519, 2530, 2531, 2558, 2558, 2561, 2562,
    2620, 2620, 2625, 2626, 2631, 2632, 2635, 2637, 2641, 2641, 2672, 2673, 2677, 2677,
    2689, 2690, 2748, 2748, 2753, 2757, 2759, 2760, 2765, 2765, 2786, 2787, 2810, 2815,
    2817, 2817, 2876, 2876, 2878, 2879, 2881, 2884, 2893, 2893, 2901, 2903, 2914, 2915,
    2946, 2946, 3006, 3006, 3008, 3008, 3021, 3021, 3031, 3031, 3072, 3072, 3076, 3076,
    3132, 3132, 3134, 3136, 3142, 3144, 3146, 3149, 3157, 3158, 3170, 3171, 3201, 3201,
    3260, 3260, 3263, 3264, 3266, 3266, 3270, 3272, 3274, 3277, 3285, 3286, 3298, 3299,
    3328, 3329, 3387, 3388, 3390, 3390, 3393, 3396, 3405, 3405, 3415, 3415, 3426, 3427,
    3457, 3457, 3530, 3530, 3535, 3535, 3538, 3540, 3542, 3542, 3551, 3551, 3633, 3633,
    3636, 3642, 3655, 3662, 3761, 3761, 3764, 3772, 3784, 3790, 3864, 3865, 3893, 3893,
    3895, 3895, 3897, 3897, 3953, 3966, 3968, 3972, 3974, 3975, 3981, 3991, 3993, 4028,
    4038, 4038, 4141, 4144, 4146, 4151, 4153, 4154, 4157, 4158, 4184, 4185, 4190, 4192,
    4209, 4212, 4226, 4226, 4229, 4230, 4237, 4237, 4253, 4253, 4957, 4959, 5906, 5909,
    5938, 5940, 5970, 5971, 6002, 6003, 6071, 6077, 6086, 6086, 6089, 6099, 6109, 6109,
    6277, 6278, 6313, 6313, 6432, 6434, 6439, 6440, 6450, 6450, 6457, 6459, 6679, 6680,
    6683, 6683, 6742, 6742, 6744, 6750, 6752, 6752, 6754, 6754, 6757, 6764, 6771, 6780,
    6783, 6783, 6832, 6877, 6880, 6891, 6912, 6915, 6964, 6973, 6978, 6980, 7019, 7027,
    7040, 7041, 7074, 7077, 7080, 7085, 7142, 7142, 7144, 7145, 7149, 7149, 7151, 7155,
    7212, 7219, 7222, 7223, 7376, 7378, 7380, 7392, 7394, 7400, 7405, 7405, 7412, 7412,
    7416, 7417, 7616, 7679, 8400, 8432, 11503, 11505, 11647, 11647, 11744, 11775, 12330, 12335,
    12441, 12442, 42607, 42610, 42612, 42621, 42654, 42655, 42736, 42737, 43010, 43010,
    43014, 43014, 43019, 43019, 43045, 43046, 43052, 43052, 43204, 43205, 43232, 43249,
    43263, 43263, 43302, 43309, 43335, 43345, 43347, 43347, 43392, 43394, 43443, 43443,
    43446, 43449, 43452, 43453, 43456, 43456, 43493, 43493, 43561, 43566, 43569, 43570,
    43573, 43574, 43587, 43587, 43596, 43596, 43644, 43644, 43696, 43696, 43698, 43700,
    43703, 43704, 43710, 43711, 43713, 43713, 43756, 43757, 43766, 43766, 44005, 44005,
    44008, 44008, 44013, 44013, 64286, 64286, 65056, 65071, 66045, 66045, 66272, 66272,
    66422, 66426, 68097, 68099, 68101, 68102, 68108, 68111, 68152, 68154, 68159, 68159,
    68325, 68326, 68900, 68903, 68969, 68973, 69291, 69292, 69370, 69375, 69446, 69456,
    69506, 69509, 69633, 69633, 69688, 69702, 69744, 69744, 69747, 69748, 69759, 69761,
    69811, 69814, 69817, 69818, 69826, 69826, 69888, 69890, 69927, 69931, 69933, 69940,
    70003, 70003, 70016, 70017, 70070, 70078, 70080, 70080, 70089, 70092, 70095, 70095,
    70191, 70193, 70196, 70199, 70206, 70206, 70209, 70209, 70367, 70367, 70371, 70378,
    70400, 70401, 70459, 70460, 70462, 70462, 70464, 70464, 70477, 70477, 70487, 70487,
    70502, 70508, 70512, 70516, 70584, 70584, 70587, 70592, 70594, 70594, 70597, 70597,
    70599, 70601, 70606, 70608, 70610, 70610, 70625, 70626, 70712, 70719, 70722, 70724,
    70726, 70726, 70750, 70750, 70832, 70832, 70835, 70840, 70842, 70842, 70845, 70845,
    70847, 70848, 70850, 70851, 71087, 71087, 71090, 71093, 71100, 71101, 71103, 71104,
    71132, 71133, 71219, 71226, 71229, 71229, 71231, 71232, 71339, 71339, 71341, 71341,
    71344, 71351, 71453, 71453, 71455, 71455, 71458, 71461, 71463, 71467, 71727, 71735,
    71737, 71738, 71984, 71984, 71995, 71998, 72003, 72003, 72148, 72151, 72154, 72155,
    72160, 72160, 72193, 72202, 72243, 72248, 72251, 72254, 72263, 72263, 72273, 72278,
    72281, 72283, 72330, 72342, 72344, 72345, 72544, 72544, 72546, 72548, 72550, 72550,
    72752, 72758, 72760, 72765, 72767, 72767, 72850, 72871, 72874, 72880, 72882, 72883,
    72885, 72886, 73009, 73014, 73018, 73018, 73020, 73021, 73023, 73029, 73031, 73031,
    73104, 73105, 73109, 73109, 73111, 73111, 73459, 73460, 73472, 73473, 73526, 73530,
    73536, 73538, 73562, 73562, 78912, 78912, 78919, 78933, 90398, 90409, 90413, 90415,
    92912, 92916, 92976, 92982, 94031, 94031, 94095, 94098, 94180, 94180, 94192, 94193,
    113821, 113822, 118528, 118573, 118576, 118598, 119141, 119145, 119149, 119154,
    119163, 119170, 119173, 119179, 119210, 119213, 119362, 119364, 121344, 121398,
    121403, 121452, 121461, 121461, 121476, 121476, 121499, 121503, 121505, 121519,
    122880, 122886, 122888, 122904, 122907, 122913, 122915, 122916, 122918, 122922,
    123023, 123023, 123184, 123190, 123566, 123566, 123628, 123631, 124140, 124143,
    124398, 124399, 124643, 124643, 124646, 124646, 124654, 124655, 124661, 124661,
    125136, 125142, 125252, 125258
};

/* Whether `code` is one of `BUSTY_GRAPHEME_EXTENDED`'s scalars. */
static int busty_grapheme_extended(uint32_t code) {
    size_t count = sizeof BUSTY_GRAPHEME_EXTENDED / sizeof BUSTY_GRAPHEME_EXTENDED[0] / 2;
    size_t lo = 0;
    size_t hi = count;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        uint32_t start = BUSTY_GRAPHEME_EXTENDED[mid * 2];
        uint32_t stop = BUSTY_GRAPHEME_EXTENDED[mid * 2 + 1];
        if (code < start) {
            hi = mid;
        } else if (code > stop) {
            lo = mid + 1;
        } else {
            return 1;
        }
    }
    return 0;
}

/* rustc's `str::escape_debug` decision for one scalar, as the surface reads it:
 * `0` printed as its own bytes, `1` escaped wherever it sits, `2` escaped only
 * as a text's first scalar. The single quote is the one character the two
 * escape sets disagree about besides the grapheme-extended runs — `Debug for
 * str` prints `'`, and `str::escape_debug` escapes it, which is why the two
 * spellings are not interchangeable. */
int busty_escape_kind(unsigned int code) {
    if (code == 0x27) {
        return 1;
    }
    if (!busty_escaped(code)) {
        return 0;
    }
    if (busty_grapheme_extended(code)) {
        return 2;
    }
    return 1;
}

/* `value` in lowercase hex with no padding: what rustc writes inside `\u{…}`.
 * Written by hand rather than with `snprintf`, because a `snprintf` in this
 * position is a call glibc's `_FORTIFY_SOURCE` checks against the block the
 * caller declared, and a size argument that is merely large enough for the
 * digits — not for the whole block — aborts the process. */
static size_t busty_write_hex(char *out, uint32_t value) {
    /* Exactly full at a `u32`'s worst case: `\u{ffffffff}` is eight hex digits,
     * and the loop shifts until the value is zero, so it cannot write a ninth.
     * The caller's block has room for the escape it was sized for (`len * 6 + 2`,
     * where one escaped scalar spends at most eleven of its twenty-four bytes),
     * so this block is the only thing that would break if the shift ever stopped
     * early. */
    char digits[8];
    size_t n = 0;
    do {
        unsigned digit = value & 0xF;
        digits[n++] = (char)(digit < 10 ? '0' + digit : 'a' + digit - 10);
        value >>= 4;
    } while (value != 0);
    for (size_t i = 0; i < n; i++) {
        out[i] = digits[n - 1 - i];
    }
    return n;
}

/* The scalar value at `at` and how many bytes it took. A `&str` in this build
 * is always well-formed — a literal is, and the only other way to get one is
 * `String::as_str` on bytes this compiler wrote from valid scalars — so the
 * decoder has no error path; a byte that starts no sequence is answered as
 * itself rather than read past the end. */
static uint32_t busty_utf8_decode(const char *text, size_t len, size_t at, size_t *width) {
    unsigned char first = (unsigned char)text[at];
    if (first < 0x80) {
        *width = 1;
        return first;
    }
    if ((first & 0xE0) == 0xC0 && at + 1 < len) {
        *width = 2;
        return ((uint32_t)(first & 0x1F) << 6) | ((unsigned char)text[at + 1] & 0x3F);
    }
    if ((first & 0xF0) == 0xE0 && at + 2 < len) {
        *width = 3;
        return ((uint32_t)(first & 0x0F) << 12) | (((uint32_t)((unsigned char)text[at + 1] & 0x3F)) << 6)
             | ((unsigned char)text[at + 2] & 0x3F);
    }
    if ((first & 0xF8) == 0xF0 && at + 3 < len) {
        *width = 4;
        return ((uint32_t)(first & 0x07) << 18) | (((uint32_t)((unsigned char)text[at + 1] & 0x3F)) << 12)
             | (((uint32_t)((unsigned char)text[at + 2] & 0x3F)) << 6) | ((unsigned char)text[at + 3] & 0x3F);
    }
    *width = 1;
    return first;
}

/* The bytes a `{:?}` string writes: a quote, `text` with rustc's escapes, a
 * quote. Six bytes is the most one input byte becomes (`\u{1f}`), and the
 * quotes are two, so the block is that wide and no write can pass its end —
 * each escape is written by hand and the hex digits of a scalar never exceed
 * the room the scalar's own bytes left. */
static const char *busty_spec_str_quoted(const char *text, size_t len, size_t *out_len) {
    size_t cap = len * 6 + 2;
    char *out = (char *)busty_std_alloc(cap);
    size_t at = 0;
    out[at++] = '"';
    size_t i = 0;
    while (i < len) {
        size_t width = 1;
        uint32_t code = busty_utf8_decode(text, len, i, &width);
        if (code == 0x09) {
            out[at++] = '\\';
            out[at++] = 't';
        } else if (code == 0x0A) {
            out[at++] = '\\';
            out[at++] = 'n';
        } else if (code == 0x0D) {
            out[at++] = '\\';
            out[at++] = 'r';
        } else if (code == 0x5C) {
            out[at++] = '\\';
            out[at++] = '\\';
        } else if (code == 0x22) {
            out[at++] = '\\';
            out[at++] = '"';
        } else if (code == 0) {
            out[at++] = '\\';
            out[at++] = '0';
        } else if (busty_escaped(code)) {
            out[at++] = '\\';
            out[at++] = 'u';
            out[at++] = '{';
            at += busty_write_hex(out + at, code);
            out[at++] = '}';
        } else {
            memcpy(out + at, text + i, width);
            at += width;
        }
        i += width;
    }
    out[at++] = '"';
    *out_len = at;
    return out;
}

/* A string at the placeholder's flags: a precision truncates it to that many
 * characters, and the width pads what is left, on the left when the format
 * named no alignment — rustc's default for text. `{:?}` reads neither: rustc's
 * `Debug` for a string writes the quotes and the escaped bytes itself and never
 * reaches the formatter's padding, so `{:.2?}` of "abcdef" is the whole string
 * quoted. */
const char *busty_fmt_str_spec(const char *text, size_t len, size_t *out_len, const busty_spec *spec) {
    if (spec->debug) {
        return busty_spec_str_quoted(text, len, out_len);
    }
    size_t shown = spec->precision >= 0 ? busty_utf8_at(text, len, (size_t)spec->precision) : len;
    return busty_spec_pad("", 0, text, shown, busty_utf8_len(text, shown), spec, 0, 0, out_len);
}

/* The scalar's own UTF-8 bytes, and how many there were. Exactly full at a
 * four-byte scalar — the widest UTF-8 encoding a `char` has — and the four
 * branches below write 1, 2, 3 or 4 bytes with no path that exceeds `text[4]`.
 * What would break it is a fifth branch, or an encoder that wrote a replacement
 * character instead of the scalar it was handed. */
static size_t busty_scalar_utf8(uint32_t scalar, char *text) {
    size_t len = 0;
    if (scalar < 0x80) {
        text[len++] = (char)scalar;
    } else if (scalar < 0x800) {
        text[len++] = (char)(0xC0 | (scalar >> 6));
        text[len++] = (char)(0x80 | (scalar & 0x3F));
    } else if (scalar < 0x10000) {
        text[len++] = (char)(0xE0 | (scalar >> 12));
        text[len++] = (char)(0x80 | ((scalar >> 6) & 0x3F));
        text[len++] = (char)(0x80 | (scalar & 0x3F));
    } else {
        text[len++] = (char)(0xF0 | (scalar >> 18));
        text[len++] = (char)(0x80 | ((scalar >> 12) & 0x3F));
        text[len++] = (char)(0x80 | ((scalar >> 6) & 0x3F));
        text[len++] = (char)(0x80 | (scalar & 0x3F));
    }
    return len;
}

/* `{:?}` of a `char`: the scalar quoted, with rustc's `Debug for char` escapes.
 * That set is the string leaf's with one character swapped — `\'` is escaped here
 * and `"` is not, the mirror image of a string's `Debug`, and the defect a
 * shared leaf would introduce. Neither pads: rustc writes the quotes and the
 * escapes itself, so `{:5?}` of `'a'` is `'a'` whatever the spec says.
 *
 * The room is the two quotes and the ten bytes of the longest escape,
 * `\u{10ffff}` — sized from the escape set rather than from an ASCII intuition,
 * which is the mistake that cost a P0 in this file. */
const char *busty_fmt_char_debug(int32_t code, size_t *out_len) {
    char *out = (char *)busty_std_alloc(2 + 10);
    size_t at = 0;
    uint32_t scalar = (uint32_t)code;
    out[at++] = '\'';
    if (scalar == 0x09) {
        out[at++] = '\\';
        out[at++] = 't';
    } else if (scalar == 0x0A) {
        out[at++] = '\\';
        out[at++] = 'n';
    } else if (scalar == 0x0D) {
        out[at++] = '\\';
        out[at++] = 'r';
    } else if (scalar == 0x5C) {
        out[at++] = '\\';
        out[at++] = '\\';
    } else if (scalar == 0x27) {
        out[at++] = '\\';
        out[at++] = '\'';
    } else if (scalar == 0x22) {
        /* The escape table carries `"` because the string leaf escapes it; a
         * character's `Debug` prints it, which is why the two cannot share one
         * writer and this branch exists. */
        out[at++] = '"';
    } else if (scalar == 0) {
        out[at++] = '\\';
        out[at++] = '0';
    } else if (busty_escaped(scalar)) {
        out[at++] = '\\';
        out[at++] = 'u';
        out[at++] = '{';
        at += busty_write_hex(out + at, scalar);
        out[at++] = '}';
    } else {
        at += busty_scalar_utf8(scalar, out + at);
    }
    out[at++] = '\'';
    *out_len = at;
    return out;
}

/* A `char` at the placeholder's flags: its UTF-8 bytes through the string leaf,
 * which is where rustc's own `Display for char` lands — `pad` measures the
 * scalar's encoded bytes in characters, so a width pads around it, a precision
 * truncates it (`{:.0}` of a `char` is the empty string) and a fill character
 * surrounds it. The leaf copies the bytes before it answers, so the stack buffer
 * is only this call's. The record's `debug` word sends it to the quoted form
 * instead, which is a leaf rather than an impl because this build has no
 * `Debug for char`. */
const char *busty_fmt_char_spec(int32_t code, size_t *out_len, const busty_spec *spec) {
    if (spec->debug) {
        return busty_fmt_char_debug(code, out_len);
    }
    char text[4];
    size_t len = busty_scalar_utf8((uint32_t)code, text);
    return busty_fmt_str_spec(text, len, out_len, spec);
}

/* A `bool` at the placeholder's flags: the same two words a string writes, so a
 * precision truncates `true` to `tru` and a width pads it, and `{:?}` spells
 * them without the quotes a string's `Debug` adds. rustc's `Display` and `Debug`
 * for a `bool` both hand the word to the formatter's padding; its `Debug` for a
 * `str` writes its own quotes and escapes and pads nothing. */
const char *busty_fmt_bool_spec(int value, size_t *out_len, const busty_spec *spec) {
    busty_spec plain = *spec;
    plain.debug = 0;
    return busty_fmt_str_spec(value ? "true" : "false", value ? 4 : 5, out_len, &plain);
}

/* ------------------------------------------------------------- `str::replace` */

/* A `String`'s three words, laid exactly as the compiler lays them. */
typedef struct {
    const char *data;
    size_t len;
    size_t cap;
} busty_str_words;

/* `text` with every non-overlapping occurrence of `from` replaced by `to`,
 * scanning left to right and never rescanning what was written — rustc's
 * `str::replace`. An empty `from` matches at every position and at the end,
 * which is rustc's empty-pattern rule. The result is a fresh buffer (or NULL
 * for an empty result, which is a `String`'s empty state); `out` receives its
 * length and capacity, the capacity being the length, as `String::from`
 * leaves it.
 *
 * `text` and `to` may alias `from`'s storage through the caller's buffer:
 * the answer is built in its own block and the inputs are read to the end
 * before anything is freed, which is the caller's job. */
const char *busty_str_replace(
    const char *text,
    size_t text_len,
    const char *from,
    size_t from_len,
    const char *to,
    size_t to_len,
    size_t *out_len,
    size_t *out_cap
) {
    size_t count = 0;
    if (from_len == 0) {
        count = text_len + 1;
    } else if (from_len <= text_len) {
        size_t at = 0;
        while (at + from_len <= text_len) {
            if (memcmp(text + at, from, from_len) == 0) {
                count++;
                at += from_len;
            } else {
                at++;
            }
        }
    }
    size_t total = text_len + count * to_len - count * from_len;
    if (total == 0) {
        *out_len = 0;
        *out_cap = 0;
        return NULL;
    }
    char *out = (char *)busty_std_alloc(total);
    size_t written = 0;
    if (from_len == 0) {
        for (size_t i = 0; i <= text_len; i++) {
            memcpy(out + written, to, to_len);
            written += to_len;
            if (i < text_len) {
                out[written++] = text[i];
            }
        }
    } else {
        size_t at = 0;
        while (at < text_len) {
            if (at + from_len <= text_len && memcmp(text + at, from, from_len) == 0) {
                memcpy(out + written, to, to_len);
                written += to_len;
                at += from_len;
            } else {
                out[written++] = text[at++];
            }
        }
    }
    *out_len = written;
    *out_cap = written;
    return out;
}

/* `str::to_ascii_lowercase` / `str::to_ascii_uppercase`: the same bytes with the
 * letters of the ASCII alphabet folded one way or the other. Nothing at or above
 * 0x80 is decoded, so a non-ASCII scalar passes through unchanged, which is what
 * rustc's answer is: its ASCII case mapping touches `A`-`Z` and `a`-`z` only. The
 * result is a fresh buffer of the text's own length (`String`'s capacity is its
 * length, as `String::from` leaves it), or NULL for empty text. */
const char *busty_str_ascii_case(
    const char *text,
    size_t text_len,
    int upper,
    size_t *out_len,
    size_t *out_cap
) {
    if (text_len == 0) {
        *out_len = 0;
        *out_cap = 0;
        return NULL;
    }
    char *out = (char *)busty_std_alloc(text_len);
    for (size_t i = 0; i < text_len; i++) {
        unsigned char c = (unsigned char)text[i];
        if (upper) {
            if (c >= 'a' && c <= 'z') {
                c -= 32;
            }
        } else if (c >= 'A' && c <= 'Z') {
            c += 32;
        }
        out[i] = (char)c;
    }
    *out_len = text_len;
    *out_cap = text_len;
    return out;
}

/* `str::find`: the byte index of the first occurrence of `pat` in `text`, or -1.
 * An empty pattern is found at zero, which is rustc's rule; the scan is the same
 * left-to-right non-overlapping compare `replace` counts with, stopped at the
 * first hit. A pattern longer than the text never matches. */
long busty_str_find(
    const char *text,
    size_t text_len,
    const char *pat,
    size_t pat_len
) {
    if (pat_len == 0) {
        return 0;
    }
    if (pat_len > text_len) {
        return -1;
    }
    for (size_t at = 0; at + pat_len <= text_len; at++) {
        if (memcmp(text + at, pat, pat_len) == 0) {
            return (long)at;
        }
    }
    return -1;
}

/* `str::rfind`: the byte index of the *last* occurrence of `pat` in `text`, or -1.
 * `find` scanned from the front; this scans from the back and stops at the first
 * hit, which is the highest index. An empty pattern is found at `text_len`, which
 * is rustc's rule (`"abc".rfind("")` is `Some(3)`); a pattern longer than the text
 * never matches. The index is a byte offset, not a scalar offset, because the
 * compare is on bytes — a multi-byte scalar before the match counts its bytes. */
long busty_str_rfind(
    const char *text,
    size_t text_len,
    const char *pat,
    size_t pat_len
) {
    if (pat_len == 0) {
        return (long)text_len;
    }
    if (pat_len > text_len) {
        return -1;
    }
    for (size_t at = text_len - pat_len + 1; at > 0; at--) {
        size_t index = at - 1;
        if (memcmp(text + index, pat, pat_len) == 0) {
            return (long)index;
        }
    }
    return -1;
}

/* `str::repeat`: `count` copies of the text in one fresh buffer. The emitter has
 * already refused a byte count past `isize::MAX` with rustc's `capacity overflow`
 * panic, so `text_len * count` is representable here; an empty text or a zero
 * count is the empty `String`, which is NULL and no words — rustc's
 * `"".repeat(usize::MAX)` is empty for the same reason. */
const char *busty_str_repeat(
    const char *text,
    size_t text_len,
    size_t count,
    size_t *out_len,
    size_t *out_cap
) {
    size_t total = text_len * count;
    if (total == 0) {
        *out_len = 0;
        *out_cap = 0;
        return NULL;
    }
    char *out = (char *)busty_std_alloc(total);
    for (size_t i = 0; i < count; i++) {
        memcpy(out + i * text_len, text, text_len);
    }
    *out_len = total;
    *out_cap = total;
    return out;
}

/* The order of two scalar keys of one width, as `-1`, `0` or `1`: a key is
 * stored in the host's byte order and the host is little-endian, so `memcmp`
 * reads the low byte first and calls 256 less than 1. The highest differing
 * byte decides instead, and a signed key's top byte has its sign bit flipped,
 * which is a two's-complement value read big-endian: the negative keys sort
 * below the positive ones, and no key sorts by its remainder.
 *
 * This is the one rule for "which of these two scalars is below the other":
 * `[T] < [T]` over the live elements of two sequences and the sorted table's
 * keys both answer through it, so one width, `bool` or `char` cannot come to
 * order one way in a map and another way in a `Vec`. (`Vec::sort` and
 * `BinaryHeap` do not come here: both compare the loaded elements with the
 * element type's own `icmp`, which was already a value order.) */
static int busty_scalar_cmp(const unsigned char *a, const unsigned char *b, size_t width, int is_signed) {
    for (size_t i = width; i-- > 0;) {
        unsigned char ua = a[i];
        unsigned char ub = b[i];
        if (is_signed && i == width - 1) {
            ua = (unsigned char)(ua ^ 0x80u);
            ub = (unsigned char)(ub ^ 0x80u);
        }
        if (ua != ub) {
            return ua < ub ? -1 : 1;
        }
    }
    return 0;
}

/* One element's equality, by kind — `0` the element's own bytes (a number, a
 * `bool`, a `char`), `0x80` the same for a signed number, `1` text (the pair of
 * words a `&str` is and the head of a `String`), `2` an `f64` and `3` an `f32`.
 * A signed number's bytes are its value's here too: two integers are equal
 * exactly when their bytes are. Floats compare with C's `==`, which
 * is IEEE's: a `NaN` is unequal to itself and the two zeroes are equal, exactly
 * as rustc's `PartialEq` is.
 *
 * This is the one rule for "are these two elements the same value": `[T] == [T]`
 * walks its two buffers with it, and `Vec::dedup` asks it about two neighbours.
 * A second copy of this comparison in the generated code is how the two would
 * come to disagree. */
int busty_vec_eq(const char *a, size_t a_len, const char *b, size_t b_len, size_t stride, size_t kind);

int busty_elem_eq(const char *ea, const char *eb, size_t stride, size_t kind) {
    if (kind == 1) {
        const char *da;
        const char *db;
        size_t la;
        size_t lb;
        memcpy(&da, ea, sizeof da);
        memcpy(&db, eb, sizeof db);
        memcpy(&la, ea + sizeof da, sizeof la);
        memcpy(&lb, eb + sizeof db, sizeof lb);
        if (la != lb) {
            return 0;
        }
        if (la != 0 && memcmp(da, db, la) != 0) {
            return 0;
        }
    } else if (kind == 2) {
        double va;
        double vb;
        memcpy(&va, ea, sizeof va);
        memcpy(&vb, eb, sizeof vb);
        if (!(va == vb)) {
            return 0;
        }
    } else if (kind == 3) {
        float va;
        float vb;
        memcpy(&va, ea, sizeof va);
        memcpy(&vb, eb, sizeof vb);
        if (!(va == vb)) {
            return 0;
        }
    } else if (kind == 4) {
        const char *ad;
        const char *bd;
        size_t al;
        size_t bl;
        memcpy(&ad, ea, sizeof ad);
        memcpy(&bd, eb, sizeof bd);
        memcpy(&al, ea + 8, sizeof al);
        memcpy(&bl, eb + 8, sizeof bl);
        if (!busty_vec_eq(ad, al, bd, bl, 24, 1)) {
            return 0;
        }
    } else if (memcmp(ea, eb, stride) != 0) {
        return 0;
    }
    return 1;
}

/* `[T] == [T]`: the lengths first, then every element compared by `busty_elem_eq`. */
int busty_vec_eq(
    const char *a,
    size_t a_len,
    const char *b,
    size_t b_len,
    size_t stride,
    size_t kind
) {
    if (a_len != b_len) {
        return 0;
    }
    for (size_t i = 0; i < a_len; i++) {
        if (!busty_elem_eq(a + i * stride, b + i * stride, stride, kind)) {
            return 0;
        }
    }
    return 1;
}

/* One element's order, by the same kinds `busty_elem_eq` answers: `-1`, `0`, `1`,
 * and `2` for a pair the build has no order for — the two floats when a `NaN` is
 * in the pair, which is rustc's `None` from `partial_cmp` and makes every one of
 * the four operators false rather than inventing a direction. Text compares by
 * `memcmp` over the shorter run and then by length, exactly as `str`'s own order
 * does; the numbers, `bool` and `char` compare by `busty_scalar_cmp`, which is
 * the value's order rather than its bytes' — reading the low byte first called
 * `256` less than `1` on this little-endian host, in `[u32] < [u32]` and in every
 * one of the four operators over a `Vec`.
 *
 * This is the one rule for "which of these two elements is below the other":
 * `[T] < [T]` walks its buffers with it. A second copy in the generated code is
 * how the two would come to disagree. */
int busty_elem_cmp(const char *ea, const char *eb, size_t stride, size_t kind) {
    if (kind == 1) {
        const char *da;
        const char *db;
        size_t la;
        size_t lb;
        memcpy(&da, ea, sizeof da);
        memcpy(&db, eb, sizeof db);
        memcpy(&la, ea + sizeof da, sizeof la);
        memcpy(&lb, eb + sizeof db, sizeof lb);
        size_t shared = la < lb ? la : lb;
        if (shared != 0) {
            int order = memcmp(da, db, shared);
            if (order != 0) {
                return order < 0 ? -1 : 1;
            }
        }
        if (la < lb) {
            return -1;
        }
        return la > lb ? 1 : 0;
    }
    if (kind == 2) {
        double va;
        double vb;
        memcpy(&va, ea, sizeof va);
        memcpy(&vb, eb, sizeof vb);
        if (va < vb) {
            return -1;
        }
        if (va > vb) {
            return 1;
        }
        return (va == vb) ? 0 : 2;
    }
    if (kind == 3) {
        float va;
        float vb;
        memcpy(&va, ea, sizeof va);
        memcpy(&vb, eb, sizeof vb);
        if (va < vb) {
            return -1;
        }
        if (va > vb) {
            return 1;
        }
        return (va == vb) ? 0 : 2;
    }
    return busty_scalar_cmp((const unsigned char *)ea, (const unsigned char *)eb, stride, (kind & 0x80u) != 0);
}

/* `[T].cmp(&[T])`: rustc's lexicographic order. The elements are compared until
 * one differs, and a buffer that ran out first is the lesser one — so the length
 * is the *last* thing that decides, not the first: `[9] < [1, 0]` is false in
 * rustc because the first element already decided. */
int busty_vec_cmp(
    const char *a,
    size_t a_len,
    const char *b,
    size_t b_len,
    size_t stride,
    size_t kind
) {
    size_t shared = a_len < b_len ? a_len : b_len;
    for (size_t i = 0; i < shared; i++) {
        int order = busty_elem_cmp(a + i * stride, b + i * stride, stride, kind);
        if (order != 0) {
            return order;
        }
    }
    if (a_len < b_len) {
        return -1;
    }
    return a_len > b_len ? 1 : 0;
}

/* `[T]::join(sep)` over text elements: every element's first two words are its
 * bytes and their count — a `&str`'s pair, and the head of a `String`'s three —
 * so one loop over the stride builds the answer. `count` elements sit at
 * `items`, `stride` bytes apart, and the separator is written between them.
 * The buffer is the allocator's, and `*out_len`/`*out_cap` are its own; no
 * elements are allocated, so the answer owns nothing its elements do. */
const char *busty_str_join(
    const char *items,
    size_t count,
    size_t stride,
    const char *sep,
    size_t sep_len,
    size_t *out_len,
    size_t *out_cap
) {
    size_t total = 0;
    for (size_t i = 0; i < count; i++) {
        size_t len;
        memcpy(&len, items + i * stride + sizeof(const char *), sizeof len);
        total += len;
        if (i + 1 < count) {
            total += sep_len;
        }
    }
    if (total == 0) {
        *out_len = 0;
        *out_cap = 0;
        return NULL;
    }
    char *out = (char *)busty_std_alloc(total);
    size_t written = 0;
    for (size_t i = 0; i < count; i++) {
        const char *data;
        size_t len;
        memcpy(&data, items + i * stride, sizeof data);
        memcpy(&len, items + i * stride + sizeof data, sizeof len);
        if (len != 0) {
            memcpy(out + written, data, len);
            written += len;
        }
        if (i + 1 < count) {
            if (sep_len != 0) {
                memcpy(out + written, sep, sep_len);
                written += sep_len;
            }
        }
    }
    *out_len = written;
    *out_cap = written;
    return out;
}

/* `str::trim` / `trim_start` / `trim_end`: the trimmed text's data and length —
 * a view into the input, nothing copied. *out_len receives the length, and
 * `mode` says which edges to strip: 0 both, 1 leading only, 2 trailing only,
 * which is `trim`, `trim_start` and `trim_end` respectively. The whitespace set
 * is ASCII (space, tab, newline, carriage return, vertical tab, form feed), which
 * is what rustc strips for the ASCII inputs this build writes; full Unicode
 * whitespace needs decoding the runtime does not do. */
const char *busty_str_trim(
    const char *text,
    size_t text_len,
    size_t *out_len,
    size_t mode
) {
    size_t lo = 0;
    size_t hi = text_len;
    if (mode != 2) {
        while (lo < hi) {
            char c = text[lo];
            if (c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f') {
                lo++;
            } else {
                break;
            }
        }
    }
    if (mode != 1) {
        while (hi > lo) {
            char c = text[hi - 1];
            if (c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f') {
                hi--;
            } else {
                break;
            }
        }
    }
    *out_len = hi - lo;
    return text + lo;
}

/* `str::starts_with` (kind 0), `ends_with` (1), `contains` (2): 1 when the
 * byte-wise test holds, 0 otherwise. An empty pattern is a prefix and a
 * suffix and is contained everywhere, as rustc's are. */
int busty_str_test(
    const char *text,
    size_t text_len,
    const char *pat,
    size_t pat_len,
    long kind
) {
    if (pat_len == 0) {
        return 1;
    }
    if (pat_len > text_len) {
        return 0;
    }
    if (kind == 0) {
        return memcmp(text, pat, pat_len) == 0;
    }
    if (kind == 1) {
        return memcmp(text + text_len - pat_len, pat, pat_len) == 0;
    }
    for (size_t at = 0; at + pat_len <= text_len; at++) {
        if (memcmp(text + at, pat, pat_len) == 0) {
            return 1;
        }
    }
    return 0;
}

/* ----------------------------------------------------------------- catch_unwind */

/* The checkpoint record `catch_unwind` arms. It is one of the unwind chain's
 * records, laid out as the walker expects: `next` is the previous record and
 * `cleanup` is the function the walker reaches through it — but a catch
 * record's cleanup is `__busty_catch_cleanup` (below), which longjmps back
 * to the guarded call instead of running glue, because the frames between
 * the panic and the catch already ran their own cleanup on the way in.
 * `armed` is 1 while the call is guarded and cleared (`busty_catch_disarm`)
 * before the record is popped; the cleanup checks it and only longjmps
 * while armed. `env` is a `jmp_buf` — 200 bytes on glibc x86-64 — and
 * codegen allocates the record at the width its own target's `setjmp`
 * needs: 24 bytes of header plus the buffer.
 *
 * `busty_catch_disarm` is codegen's own emitted sequence (clear `armed`,
 * restore `@busty_unwind_top`, free the record) rather than a call here:
 * inlining it keeps `@busty_unwind_top` and `malloc` out of this file's
 * symbol surface. This file owns only the two libc calls. */
typedef struct busty_catch {
    void *next;
    void *cleanup;
    volatile int armed;
    jmp_buf env;
} busty_catch;

/* The longjmp half of the checkpoint. The `setjmp` half is *inline at the
 * call site codegen emits* (`declare i32 @_setjmp(ptr)` in the guarded
 * function's own frame), never a wrapped call: glibc's `_setjmp` saves the
 * caller's callee-saved registers and return address *as `_setjmp`'s own
 * frame sees them* — one frame deeper than its caller — so a wrapper that
 * calls `_setjmp` and returns saves a frame that has already been popped by
 * the time a longjmp resumes into it. Measured on glibc 2.39 x86-64: a
 * `noinline` wrapper resumed with the value the caller spilled before the
 * call, not the longjmp's, every time. Calling `_setjmp` directly in the
 * guarded function is the only form whose saved frame is the function's. */
__attribute__((noreturn)) void busty_catch_longjmp(busty_catch *record) {
    longjmp(record->env, 1);
    __builtin_unreachable();
}

/* ------------------------------------------------------------------- BTreeMap */

/* The key shape a `&str` and a `String` key are stored in: two words of text,
 * compared by content. */
#define BUSTY_BTREE_TEXT 0
/* The key shape a `&String` key is stored in: one word, the address of the
 * `String`, and the content compared is the one that address names. It is the
 * same order as `BUSTY_BTREE_TEXT` read one pointer further along, which is
 * what makes a borrowed text key the same table entry as the text itself. */
#define BUSTY_BTREE_TEXT_REF 0x40

/* A key of this crate's own type: the table orders it by calling `cmp`, the
 * method the key's `#[derive(Ord)]` wrote, instead of reading the key's bytes.
 * The comparator answers -1, 0 or 1 from the key's own `<` and `==` — the walk
 * `Ord::cmp` makes — and its signature is `long (*)(const void *, const void *)`,
 * `long` because the compiler's `i64` is this build's LP64 machine word. */
#define BUSTY_BTREE_USER 0x100

/* A `BTreeMap`, as a sorted array: `kind` is the key's scalar width in bytes
 * (`BTreeMap` over a `bool`/`char`/integer key), `BUSTY_BTREE_TEXT` for a
 * `&str` or `String` key, whose content orders it, or `BUSTY_BTREE_TEXT_REF`
 * for a `&String` key, whose slot is the pointer the content is read through.
 * A scalar width is compared byte by byte, highest byte
 * first, because the host is little-endian and a key's low byte decides least:
 * `memcmp` reads the low byte first and calls 256 less than 1, which ordered
 * every unsigned key wider than a byte — and every `char` — by its remainder.
 * A signed key's width carries a sign flag in its top bit, set by the compiler
 * (`kind` is width, or width | 0x80 for a signed key), and the walk flips the
 * sign bit of that highest byte, which is the byte order of a two's-complement
 * value read big-endian: the negative keys sort below the positive ones. A
 * `&str` orders by its bytes, then by length, which is rustc's `str` order, and
 * a `&String` orders by the same bytes read through the one pointer its slot
 * holds. A `BTreeSet` is this table at `vsize == 0`: there is no value column,
 * `key_at` is the whole iteration, and every value-column touch below is
 * skipped. */
typedef struct {
    size_t len;
    size_t cap;
    size_t ksize;
    size_t vsize;
    size_t kind;
    /* 1 when each key's slot begins with a buffer the table owns — a `String`
     * key. The table then gives each key's buffer back the moment it stops
     * holding that key: an insert that finds the key present, a remove, a
     * clear, and its own free. A `&str` key borrows what someone else owns, a
     * `&String` key borrows the whole string, and a scalar key holds nothing, so
     * all three are created with this clear. */
    int owned;
    /* The comparator a `BUSTY_BTREE_USER` table orders by, and NULL for every
     * table whose keys this build compares itself. */
    long (*cmp)(const void *, const void *);
    unsigned char *keys;
    unsigned char *vals;
} busty_btree;

/* The buffer an owned key's slot points at. A text key's slot begins with that
 * pointer — `busty_btree_cmp` reads the same first word — and only a table the
 * compiler created as owning has one to give back. */
static void busty_btree_release_at(busty_btree *m, size_t at) {
    if (!m->owned) {
        return;
    }
    void *buffer = NULL;
    memcpy(&buffer, m->keys + at * m->ksize, sizeof buffer);
    free(buffer);
}

/* The buffer a key argument points at, for the answers that do not store it: an
 * insert that finds the key present, and a key this build refuses to insert. */
static void busty_btree_release_key(busty_btree *m, const void *key) {
    if (!m->owned) {
        return;
    }
    void *buffer = NULL;
    memcpy(&buffer, key, sizeof buffer);
    free(buffer);
}

static void busty_btree_release_all(busty_btree *m) {
    for (size_t i = 0; i < m->len; i++) {
        busty_btree_release_at(m, i);
    }
    m->len = 0;
}

static int busty_btree_cmp(const busty_btree *m, const unsigned char *a, const unsigned char *b) {
    if (m->kind == BUSTY_BTREE_USER) {
        long order = m->cmp(a, b);
        return order < 0 ? -1 : (order > 0 ? 1 : 0);
    }
    int through_a_pointer = m->kind == BUSTY_BTREE_TEXT_REF;
    if (m->kind == BUSTY_BTREE_TEXT || through_a_pointer) {
        const unsigned char *ta = a;
        const unsigned char *tb = b;
        if (through_a_pointer) {
            /* The slot holds the address of the `String`, and the text is that
             * `String`'s own first two words. A key that was never stored — the
             * probe a lookup passes — is the same shape, so both sides step the
             * one pointer. */
            const unsigned char *pa = NULL;
            const unsigned char *pb = NULL;
            memcpy(&pa, a, sizeof pa);
            memcpy(&pb, b, sizeof pb);
            ta = pa;
            tb = pb;
        }
        const char *sta = NULL;
        const char *stb = NULL;
        size_t la = 0;
        size_t lb = 0;
        memcpy(&sta, ta, sizeof sta);
        memcpy(&la, ta + sizeof sta, sizeof la);
        memcpy(&stb, tb, sizeof stb);
        memcpy(&lb, tb + sizeof stb, sizeof lb);
        size_t n = la < lb ? la : lb;
        int c = n == 0 ? 0 : memcmp(sta, stb, n);
        if (c != 0) {
            return c;
        }
        if (la != lb) {
            return la < lb ? -1 : 1;
        }
        return 0;
    }
    size_t width = m->kind & 0x7fu;
    int is_signed = (m->kind & 0x80u) != 0;
    return busty_scalar_cmp(a, b, width, is_signed);
}

/* The index of `key`, or of the slot it belongs at, in `*found`. */
static size_t busty_btree_at(const busty_btree *m, const void *key, int *found) {
    size_t lo = 0;
    size_t hi = m->len;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        int c = busty_btree_cmp(m, m->keys + mid * m->ksize, (const unsigned char *)key);
        if (c == 0) {
            *found = 1;
            return mid;
        }
        if (c < 0) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    *found = 0;
    return lo;
}

void *busty_btree_new_with_cmp(size_t ksize, size_t vsize, size_t kind, long owned, void *cmp);

void *busty_btree_new(size_t ksize, size_t vsize, size_t kind, long owned) {
    return busty_btree_new_with_cmp(ksize, vsize, kind, owned, NULL);
}

/* The same block, ordered by a comparator the caller owns. The two entry points
 * are separate rather than one five-argument function so that an object compiled
 * before a user-typed key existed — its call site has four arguments — keeps
 * calling the shape it was compiled against. */
void *busty_btree_new_with_cmp(size_t ksize, size_t vsize, size_t kind, long owned, void *cmp) {
    busty_btree *m = (busty_btree *)busty_std_alloc(sizeof(busty_btree));
    m->len = 0;
    m->cap = 0;
    m->ksize = ksize;
    m->vsize = vsize;
    m->kind = kind;
    m->owned = owned != 0;
    m->cmp = (long (*)(const void *, const void *))cmp;
    m->keys = NULL;
    m->vals = NULL;
    return m;
}

size_t busty_btree_len(void *mp) {
    const busty_btree *m = (const busty_btree *)mp;
    return m == NULL ? 0 : m->len;
}

void busty_btree_free(void *mp) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return;
    }
    busty_btree_release_all(m);
    free(m->keys);
    free(m->vals);
    free(m);
}

static void busty_btree_grow(busty_btree *m, size_t need) {
    if (need <= m->cap) {
        return;
    }
    size_t cap = m->cap == 0 ? 8 : m->cap;
    while (cap < need) {
        cap *= 2;
    }
    m->keys = (unsigned char *)realloc(m->keys, cap * m->ksize);
    if (m->keys == NULL) {
        busty_std_oom();
    }
    /* A `BTreeSet` is this table at value width 0: there is no value column to
     * grow, and `realloc(p, 0)` would free the buffer and answer NULL, which
     * reads as a failed allocation. The column stays null. */
    if (m->vsize != 0) {
        m->vals = (unsigned char *)realloc(m->vals, cap * m->vsize);
        if (m->vals == NULL) {
            busty_std_oom();
        }
    }
    m->cap = cap;
}

/* `insert`: 1 and the replaced value written to `old` when the key was
 * present, 0 otherwise. */
int busty_btree_insert(void *mp, const void *key, const void *value, void *old) {
    busty_btree *m = (busty_btree *)mp;
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    if (found) {
        /* The key was already here, so the argument was not stored: rustc's
         * `insert` drops it, and this table gives back what it owns. */
        busty_btree_release_key(m, key);
        /* No value column is a set: nothing to read out and nothing to write. */
        if (m->vsize == 0) {
            return 1;
        }
        if (old != NULL) {
            memcpy(old, m->vals + at * m->vsize, m->vsize);
        }
        memcpy(m->vals + at * m->vsize, value, m->vsize);
        return 1;
    }
    busty_btree_grow(m, m->len + 1);
    memmove(m->keys + (at + 1) * m->ksize, m->keys + at * m->ksize, (m->len - at) * m->ksize);
    memcpy(m->keys + at * m->ksize, key, m->ksize);
    if (m->vsize != 0) {
        memmove(m->vals + (at + 1) * m->vsize, m->vals + at * m->vsize, (m->len - at) * m->vsize);
        memcpy(m->vals + at * m->vsize, value, m->vsize);
    }
    m->len++;
    return 0;
}

/* `entry(k).or_insert(v)`: 1 when the value went in, 0 when the key was already
 * there. `insert` above replaces a stored value, which is what `BTreeMap::insert`
 * promises and what `or_insert` must not do — an existing entry keeps the value it
 * had.
 *
 * The key is *not* released on the present path, unlike `insert`'s: the caller
 * re-probes with it immediately after this returns (`busty_btree_get`), so
 * releasing it here would hand the lookup a freed buffer. A text key therefore
 * costs one unreleased copy when the entry already existed, which is a leak this
 * build accepts rather than a read of freed memory. */
int busty_btree_insert_absent(void *mp, const void *key, const void *value) {
    busty_btree *m = (busty_btree *)mp;
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    if (found) {
        return 0;
    }
    busty_btree_grow(m, m->len + 1);
    memmove(m->keys + (at + 1) * m->ksize, m->keys + at * m->ksize, (m->len - at) * m->ksize);
    memcpy(m->keys + at * m->ksize, key, m->ksize);
    if (m->vsize != 0) {
        memmove(m->vals + (at + 1) * m->vsize, m->vals + at * m->vsize, (m->len - at) * m->vsize);
        memcpy(m->vals + at * m->vsize, value, m->vsize);
    }
    m->len++;
    return 1;
}

/* The key an `or_insert` offered and did not store: the entry point above leaves
 * it to the caller, because the caller re-probes with it immediately and a release
 * there would hand the probe a freed buffer. This is the release, once the probe has
 * answered. */
void busty_btree_release_unstored_key(void *mp, const void *key) {
    busty_btree_release_key((busty_btree *)mp, key);
}

/* An `OccupiedEntry` read after its table lost the key. rustc refuses that
 * program at checkout because its entry borrows the map; this build's entry
 * carries the block and key, so the read ends here rather than dereferencing
 * null. */
void busty_btree_entry_missing(void) {
    static const char message[] = "entry read after its map changed\n";
    if (write(2, message, sizeof message - 1) < 0) {
    }
    abort();
}

/* `OccupiedEntry::insert`: the value at the occupied slot is moved out to `old`
 * and `value` takes its place. An occupied entry whose map lost the key — a
 * `remove` between the `entry` and this call, which rustc refuses at checkout
 * because the entry borrows the map — ends at the same loud abort. */
void busty_btree_entry_insert(void *mp, const void *key, const void *value, void *old) {
    busty_btree *m = (busty_btree *)mp;
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    if (!found) {
        busty_btree_entry_missing();
        return;
    }
    memcpy(old, m->vals + at * m->vsize, m->vsize);
    memcpy(m->vals + at * m->vsize, value, m->vsize);
}

/* The value's address for `key`, or NULL. */
void *busty_btree_get(void *mp, const void *key) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return NULL;
    }
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    return found ? (void *)(m->vals + at * m->vsize) : NULL;
}

int busty_btree_contains(void *mp, const void *key) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return 0;
    }
    int found = 0;
    (void)busty_btree_at(m, key, &found);
    return found;
}

/* `remove`: 1 and the taken value written to `old` when present. */
int busty_btree_remove(void *mp, const void *key, void *old) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return 0;
    }
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    if (!found) {
        return 0;
    }
    if (m->vsize != 0) {
        if (old != NULL) {
            memcpy(old, m->vals + at * m->vsize, m->vsize);
        }
        memmove(m->vals + at * m->vsize, m->vals + (at + 1) * m->vsize, (m->len - at - 1) * m->vsize);
    }
    busty_btree_release_at(m, at);
    memmove(m->keys + at * m->ksize, m->keys + (at + 1) * m->ksize, (m->len - at - 1) * m->ksize);
    m->len--;
    return 1;
}

/* `OccupiedEntry::remove`: the value at the occupied slot is moved out to `old`
 * and the slot goes, the key the table kept released with it. The entry's own
 * probe key is the caller's to give back, exactly as `into_mut`'s is. An
 * occupied entry whose map lost the key — a `remove` between the `entry` and
 * this call, which rustc refuses at checkout because the entry borrows the map
 * — ends at the loud abort rather than taking whatever sits at a stale index. */
void busty_btree_entry_remove(void *mp, const void *key, void *old) {
    busty_btree *m = (busty_btree *)mp;
    if (!busty_btree_remove(m, key, old)) {
        busty_btree_entry_missing();
    }
}

/* `OccupiedEntry::remove_entry`: the key the table kept and the value from its
 * slot are copied out to the caller's pair and the slot goes. The key is moved
 * rather than released — the pair owns it now — while `busty_btree_remove`
 * releases the key of a removal that answers only the value. The entry's own
 * probe key is the caller's to give back, exactly as `remove`'s is. */
void busty_btree_entry_remove_entry(void *mp, const void *key, void *key_out, void *value_out) {
    busty_btree *m = (busty_btree *)mp;
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    if (!found) {
        busty_btree_entry_missing();
        return;
    }
    memcpy(key_out, m->keys + at * m->ksize, m->ksize);
    if (m->vsize != 0) {
        memcpy(value_out, m->vals + at * m->vsize, m->vsize);
        memmove(m->vals + at * m->vsize, m->vals + (at + 1) * m->vsize, (m->len - at - 1) * m->vsize);
    }
    memmove(m->keys + at * m->ksize, m->keys + (at + 1) * m->ksize, (m->len - at - 1) * m->ksize);
    m->len--;
}


/* A range's bound key, once the walk that took it has ended: a `String` bound
 * was moved into the range, so the key's buffer is the range's to give back and
 * a `&str` bound is a borrow the table never owned. `busty_btree_release_key`
 * already answers exactly that, off the table's own ownership flag. */
void busty_btree_release_bound(void *mp, const void *key) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return;
    }
    busty_btree_release_key(m, key);
}

/* `BTreeSet::clear`: the table forgets its length and keeps its buffer, which
 * is rustc's `clear` — it drops the values and retains the capacity. A set has
 * no value column and this table's keys are scalars or borrowed text, so there
 * is nothing to drop either way. */
void busty_btree_clear(void *mp) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL) {
        return;
    }
    busty_btree_release_all(m);
}

/* `BTreeMap::append`: take each source entry in key order and insert it into
 * the destination, zeroing the source's slot so its later release cannot free a
 * buffer the destination now owns. A colliding key's destination value has
 * already been dropped by the caller, and `busty_btree_insert` gives back the
 * source's key buffer on that collision and overwrites the value. */
void busty_btree_append(void *dstp, void *srcp) {
    busty_btree *dst = (busty_btree *)dstp;
    busty_btree *src = (busty_btree *)srcp;
    if (dst == NULL || src == NULL || dst == src) {
        return;
    }
    while (src->len > 0) {
        busty_btree_insert(dst, src->keys, src->vsize != 0 ? src->vals : NULL, NULL);
        memset(src->keys, 0, src->ksize);
        if (src->vsize != 0) {
            memset(src->vals, 0, src->vsize);
        }
        src->len--;
        if (src->len > 0) {
            memmove(src->keys, src->keys + src->ksize, src->len * src->ksize);
            if (src->vsize != 0) {
                memmove(src->vals, src->vals + src->vsize, src->len * src->vsize);
            }
        }
    }
}

/* `BTreeSet::range`'s ends: the index the key would occupy — the first entry
 * that is not less than `key`, or, with `after` set, the first that is greater
 * than it. `busty_btree_at` already answers that insertion point, so a range is
 * two binary searches on the same table and its walk is the table's own order. */
size_t busty_btree_bound(void *mp, const void *key, long after) {
    const busty_btree *m = (const busty_btree *)mp;
    int found = 0;
    size_t at = busty_btree_at(m, key, &found);
    if (after && found) {
        return at + 1;
    }
    return at;
}

/* The key's and value's addresses at the `i`th entry in key order. The map
 * only grows by insert, so an index a caller holds between calls is stable
 * unless it inserts or removes — the same contract the hash table's slot
 * index carries. `i` at or past the length answers NULL. */
void *busty_btree_key_at(void *mp, size_t i) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL || i >= m->len) {
        return NULL;
    }
    return (void *)(m->keys + i * m->ksize);
}

/* The key at `i` taken out of the table for a by-value iteration: the bytes go
 * to `out` and a table that owns its key buffers forgets the one it gave away,
 * so its own free cannot free it a second time. The slot stays; the walk is an
 * index into the table and the table's length does not change under it. */
void busty_btree_take_key(void *mp, size_t i, void *out) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL || i >= m->len) {
        return;
    }
    unsigned char *slot = m->keys + i * m->ksize;
    memcpy(out, slot, m->ksize);
    if (m->owned) {
        memset(slot, 0, m->ksize);
    }
}

/* The value at `i` copied out for a by-value iteration. A value column holds no
 * buffer (`ELEMENT_ROWS` is a number, a `bool`, a `char`, a `&str`, a tuple or a
 * struct of those), so the table keeps its bytes and this is a plain copy. */
void busty_btree_take_val(void *mp, size_t i, void *out) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL || i >= m->len || m->vsize == 0) {
        return;
    }
    memcpy(out, m->vals + i * m->vsize, m->vsize);
}

void *busty_btree_val_at(void *mp, size_t i) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL || i >= m->len) {
        return NULL;
    }
    return (void *)(m->vals + i * m->vsize);
}

/* `LinkedList<T>`: a doubly linked list, and every node is its own allocation.
 *
 * The value is the three words the program's frame holds — the head node, the
 * tail node and the length — so `list` here is the address of a `LinkedList<T>`
 * and never a block this runtime owns. A node is `{ value, next, prev }` with
 * the value first: a node's address is its value's, so the reference a loop
 * binds is the node address itself and no separate offset has to be carried.
 *
 * `size` is the value's own byte size, which is all the layout needs: the links
 * sit at the size rounded up to eight and eight bytes past that, so a node is
 * `align8(size) + 16` bytes and malloc's sixteen-byte alignment holds the
 * value's own alignment for every type this build lays out.
 *
 * The functions take `size` rather than a stride so that nothing here copies
 * padding: the value moves as its own bytes and the links are written by name.
 * Nothing in here touches the value's contents, which is why an element that
 * owns a buffer is refused by the checker rather than freed here.
 */
typedef struct {
    void *head;
    void *tail;
    long len;
} busty_list;

static size_t busty_list_next_at(long size) {
    return ((size_t)size + 7u) & ~(size_t)7u;
}

static size_t busty_list_node_bytes(long size) {
    return busty_list_next_at(size) + 16u;
}

static void *busty_list_node(long size) {
    void *node = busty_std_alloc(busty_list_node_bytes(size));
    memset(node, 0, busty_list_node_bytes(size));
    return node;
}

static void *busty_list_link(const void *node, long size, size_t which) {
    const unsigned char *bytes = (const unsigned char *)node;
    void *link = NULL;
    memcpy(&link, bytes + busty_list_next_at(size) + which * sizeof(void *), sizeof link);
    return link;
}

static void busty_list_set_link(void *node, long size, size_t which, void *value) {
    unsigned char *bytes = (unsigned char *)node;
    memcpy(bytes + busty_list_next_at(size) + which * sizeof(void *), &value, sizeof value);
}

void busty_list_push_back(void *lp, const void *value, long size) {
    busty_list *l = (busty_list *)lp;
    void *node = busty_list_node(size);
    memcpy(node, value, (size_t)size);
    busty_list_set_link(node, size, 1, l->tail);
    if (l->tail != NULL) {
        busty_list_set_link(l->tail, size, 0, node);
    } else {
        l->head = node;
    }
    l->tail = node;
    l->len += 1;
}

void busty_list_push_front(void *lp, const void *value, long size) {
    busty_list *l = (busty_list *)lp;
    void *node = busty_list_node(size);
    memcpy(node, value, (size_t)size);
    busty_list_set_link(node, size, 0, l->head);
    if (l->head != NULL) {
        busty_list_set_link(l->head, size, 1, node);
    } else {
        l->tail = node;
    }
    l->head = node;
    l->len += 1;
}

/* Every pop writes the value's bytes to `out` and hands the node back to the
 * allocator: the caller's answer is the value, and the node it came from is
 * gone. The answer is whether there was one. */
int busty_list_pop_front(void *lp, void *out, long size) {
    busty_list *l = (busty_list *)lp;
    void *node = l->head;
    if (node == NULL) {
        return 0;
    }
    void *next = busty_list_link(node, size, 0);
    memcpy(out, node, (size_t)size);
    free(node);
    l->head = next;
    if (next == NULL) {
        l->tail = NULL;
    } else {
        busty_list_set_link(next, size, 1, NULL);
    }
    l->len -= 1;
    return 1;
}

int busty_list_pop_back(void *lp, void *out, long size) {
    busty_list *l = (busty_list *)lp;
    void *node = l->tail;
    if (node == NULL) {
        return 0;
    }
    void *prev = busty_list_link(node, size, 1);
    memcpy(out, node, (size_t)size);
    free(node);
    l->tail = prev;
    if (prev == NULL) {
        l->head = NULL;
    } else {
        busty_list_set_link(prev, size, 0, NULL);
    }
    l->len -= 1;
    return 1;
}

/* The next node in the walk, or NULL at the end. A loop over the list holds a
 * node address across the body and asks for its successor, so a pop inside the
 * body cannot leave it reading a node that has gone: rustc's iterator has the
 * same contract, which is what makes the loop refuse a write to the list. */
void *busty_list_next(const void *node, long size) {
    if (node == NULL) {
        return NULL;
    }
    return busty_list_link(node, size, 0);
}

/* Every node back to the allocator, and the three words empty again. The list
 * block is the program's own value, so it stays; a second clear finds nothing
 * to free, which is what makes a list reusable after one. */
void busty_list_clear(void *lp, long size) {
    if (lp == NULL) {
        return;
    }
    busty_list *l = (busty_list *)lp;
    void *node = l->head;
    while (node != NULL) {
        void *next = busty_list_link(node, size, 0);
        free(node);
        node = next;
    }
    l->head = NULL;
    l->tail = NULL;
    l->len = 0;
}

#ifdef BUSTY_LIST_TEST
/* The model's own test, built by `tests/list_runtime.rs`: the corpus proves what a
 * program sees, and this proves the chain under it — order at both ends, the
 * length, a `clear` that is reusable, and a stride wider than a machine word, which
 * is where a node layout written by hand goes wrong. */
typedef struct {
    long a;
    long b;
    long c;
} list_wide;

static int list_failures = 0;

static void list_want(long got, long expected, const char *what) {
    if (got != expected) {
        printf("the list's %s read %ld and not %ld\n", what, got, expected);
        list_failures++;
    }
}

/* The walk codegen emits: the value's first word is the front node, and a node's
 * successor is what `busty_list_next` answers. */
static void *list_walk(void *lp, void *out, long len, long size) {
    unsigned char *bytes = (unsigned char *)out;
    void *node = *(void **)lp;
    long at = 0;
    while (node != NULL && at < len) {
        memcpy(bytes + at * size, node, (size_t)size);
        at++;
        node = busty_list_next(node, size);
    }
    return node;
}

int main(void) {
    long values[8];
    long list[3] = { 0, 0, 0 };
    long size = (long)sizeof(long);

    /* The node's shape, as numbers: the value's own bytes at the node's address,
     * then the two links at the size rounded up to eight. These are the figures
     * codegen agrees with — it passes the value's *size* and nothing else — so a
     * stride rounded to sixteen, or a node allocated one link short, fails here
     * before anything walks a chain and passes a stride test that only reads the
     * public entry points. */
    list_want((long)busty_list_next_at(1), 8, "the link offset of a one-byte value");
    list_want((long)busty_list_node_bytes(1), 24, "the node size of a one-byte value");
    list_want((long)busty_list_next_at(8), 8, "the link offset of an eight-byte value");
    list_want((long)busty_list_node_bytes(8), 24, "the node size of an eight-byte value");
    list_want((long)busty_list_next_at(9), 16, "the link offset of a nine-byte value");
    list_want((long)busty_list_node_bytes(9), 32, "the node size of a nine-byte value");
    list_want((long)busty_list_next_at(24), 24, "the link offset of a three-word value");
    list_want((long)busty_list_node_bytes(24), 40, "the node size of a three-word value");
    /* A value wider than a word is where a stride of `size` alone and a stride of
     * `align8(size)` differ by nothing — both are 24 here — so the nine-byte case
     * above is the one that pins the rounding. */

    /* push_back appends: the walk is the push order. */
    for (long i = 1; i <= 3; i++) {
        long value = i;
        busty_list_push_back(list, &value, size);
    }
    list_want(list[2], 3, "length after three pushes");
    list_walk(list, values, 3, size);
    list_want(values[0], 1, "first node");
    list_want(values[1], 2, "second node");
    list_want(values[2], 3, "third node");

    /* push_front prepends, and the two ends are one chain. */
    long zero = 0;
    busty_list_push_front(list, &zero, size);
    list_want(list[2], 4, "length after a front push");
    list_walk(list, values, 4, size);
    list_want(values[0], 0, "the front node");
    list_want(values[3], 3, "the back node");

    /* A pop writes the value out and takes the node away. */
    long out = -1;
    list_want(busty_list_pop_front(list, &out, size), 1, "a front pop that had one");
    list_want(out, 0, "the front pop's value");
    list_want(busty_list_pop_back(list, &out, size), 1, "a back pop that had one");
    list_want(out, 3, "the back pop's value");
    list_want(list[2], 2, "length after both pops");
    list_walk(list, values, 2, size);
    list_want(values[0], 1, "what the front pop left in front");
    list_want(values[1], 2, "what the back pop left at the back");

    /* clear, an empty pop, and reuse. */
    busty_list_clear(list, size);
    list_want(list[2], 0, "length after a clear");
    list_want(list[0], 0, "the head after a clear");
    list_want(list[1], 0, "the tail after a clear");
    list_want(busty_list_pop_front(list, &out, size), 0, "a pop of an empty list");
    long nine = 9;
    busty_list_push_back(list, &nine, size);
    list_want(list[2], 1, "length after a push onto a cleared list");
    list_walk(list, values, 1, size);
    list_want(values[0], 9, "the value pushed after a clear");

    /* A stride wider than a word: the value is three words, so the links sit past
     * it and a layout that assumed one would read a value as a link. */
    long wide[3] = { 0, 0, 0 };
    for (long i = 0; i < 5; i++) {
        list_wide value;
        value.a = i;
        value.b = i * 10;
        value.c = i * 100;
        busty_list_push_back(wide, &value, (long)sizeof value);
    }
    list_want(wide[2], 5, "the wide list's length");
    list_wide read[5];
    list_walk(wide, read, 5, (long)sizeof(list_wide));
    for (long i = 0; i < 5; i++) {
        list_want(read[i].a, i, "a wide value's first word");
        list_want(read[i].b, i * 10, "a wide value's second word");
        list_want(read[i].c, i * 100, "a wide value's third word");
    }
    list_wide taken;
    list_want(busty_list_pop_back(wide, &taken, (long)sizeof(list_wide)), 1, "a wide pop");
    list_want(taken.c, 400, "the wide pop's value");

    /* A value narrower than a word, so the padding is the node's and not the
     * value's: five bytes-wide nodes still walk in order. */
    long bytes[3] = { 0, 0, 0 };
    for (unsigned char c = 'a'; c <= 'e'; c++) {
        busty_list_push_front(bytes, &c, 1);
    }
    list_want(bytes[2], 5, "the byte list's length");
    unsigned char walked[5] = { 0, 0, 0, 0, 0 };
    list_walk(bytes, walked, 5, 1);
    list_want(walked[0], 'e', "the byte list's front");
    list_want(walked[4], 'a', "the byte list's back");

    busty_list_clear(wide, (long)sizeof(list_wide));
    busty_list_clear(bytes, 1);
    list_want(wide[2], 0, "the wide list's length after a clear");
    list_want(bytes[2], 0, "the byte list's length after a clear");

    if (list_failures != 0) {
        return 1;
    }
    puts("ok");
    return 0;
}
#endif

/* ------------------------------------------------------------------ VecDeque */

/* A `VecDeque`, as a ring: `head` is the slot the logical front sits in and
 * every position `i` in front-to-back order is slot `(head + i) % cap`. The
 * ring is what makes `push_front` a decrement (modulo the capacity) rather
 * than a shift of every element, so the order a program observes is the order
 * the elements entered and nothing about the storage is observable at all —
 * `len` counts the live elements and the front is whatever `head` names.
 *
 * Growth copies the elements out in logical order into a fresh, linear block
 * with `head = 0`; that is the one place a wrap is undone. The elements are
 * bytes: the width is the compiler's argument, and the ring frees nothing
 * inside them, which is why the checker admits no element that owns a buffer.
 * The `esize` guards below keep `malloc(0)` and a `memcpy` of nothing out of
 * the path; no element the checker admits is zero-width today. */
typedef struct {
    size_t len;
    size_t cap;
    size_t head;
    size_t esize;
    unsigned char *slots;
} busty_deque;

static unsigned char *busty_deque_slot(const busty_deque *d, size_t i) {
    return d->slots + ((d->head + i) % d->cap) * d->esize;
}

void *busty_deque_new(size_t esize, size_t cap) {
    busty_deque *d = (busty_deque *)busty_std_alloc(sizeof(busty_deque));
    d->len = 0;
    d->cap = cap;
    d->head = 0;
    d->esize = esize;
    d->slots = NULL;
    if (cap != 0 && esize != 0) {
        d->slots = (unsigned char *)busty_std_alloc(cap * esize);
    }
    return d;
}

size_t busty_deque_len(void *dp) {
    const busty_deque *d = (const busty_deque *)dp;
    return d == NULL ? 0 : d->len;
}

void busty_deque_free(void *dp) {
    busty_deque *d = (busty_deque *)dp;
    if (d == NULL) {
        return;
    }
    free(d->slots);
    free(d);
}

/* Room for `need` elements, keeping the live ones in order. */
static void busty_deque_room(busty_deque *d, size_t need) {
    if (need <= d->cap) {
        return;
    }
    size_t cap = d->cap == 0 ? 4 : d->cap;
    while (cap < need) {
        cap *= 2;
    }
    unsigned char *slots = NULL;
    if (d->esize != 0) {
        slots = (unsigned char *)busty_std_alloc(cap * d->esize);
        for (size_t i = 0; i < d->len; i++) {
            memcpy(slots + i * d->esize, busty_deque_slot(d, i), d->esize);
        }
        free(d->slots);
    }
    d->slots = slots;
    d->cap = cap;
    d->head = 0;
}

void busty_deque_push_back(void *dp, const void *value) {
    busty_deque *d = (busty_deque *)dp;
    busty_deque_room(d, d->len + 1);
    if (d->esize != 0) {
        memcpy(busty_deque_slot(d, d->len), value, d->esize);
    }
    d->len++;
}

void busty_deque_push_front(void *dp, const void *value) {
    busty_deque *d = (busty_deque *)dp;
    busty_deque_room(d, d->len + 1);
    d->head = (d->head + d->cap - 1) % d->cap;
    if (d->esize != 0) {
        memcpy(busty_deque_slot(d, 0), value, d->esize);
    }
    d->len++;
}

/* 1 and the element written to `out` at the back when there was one, 0
 * otherwise. */
int busty_deque_pop_back(void *dp, void *out) {
    busty_deque *d = (busty_deque *)dp;
    if (d == NULL || d->len == 0) {
        return 0;
    }
    d->len--;
    if (d->esize != 0 && out != NULL) {
        memcpy(out, busty_deque_slot(d, d->len), d->esize);
    }
    return 1;
}

int busty_deque_pop_front(void *dp, void *out) {
    busty_deque *d = (busty_deque *)dp;
    if (d == NULL || d->len == 0) {
        return 0;
    }
    if (d->esize != 0 && out != NULL) {
        memcpy(out, busty_deque_slot(d, 0), d->esize);
    }
    d->head = (d->head + 1) % d->cap;
    d->len--;
    return 1;
}

/* The length back to zero. The slots stay: rustc's `clear` keeps the
 * capacity, and a later push reuses the same block. */
void busty_deque_clear(void *dp) {
    busty_deque *d = (busty_deque *)dp;
    if (d == NULL) {
        return;
    }
    d->len = 0;
    d->head = 0;
}

void busty_deque_reserve(void *dp, size_t additional) {
    busty_deque *d = (busty_deque *)dp;
    if (d == NULL) {
        return;
    }
    size_t need = d->len + additional;
    if (need < d->len) {
        busty_std_oom();
    }
    if (need <= d->cap) {
        return;
    }
    /* `reserve` asks for `additional` past the length, not for a doubling:
     * the room is the length plus the ask, and it is taken in one block. */
    size_t cap = need;
    unsigned char *slots = NULL;
    if (d->esize != 0) {
        slots = (unsigned char *)busty_std_alloc(cap * d->esize);
        for (size_t i = 0; i < d->len; i++) {
            memcpy(slots + i * d->esize, busty_deque_slot(d, i), d->esize);
        }
        free(d->slots);
    }
    d->slots = slots;
    d->cap = cap;
    d->head = 0;
}

/* The element's address at the `i`th position in front-to-back order, or NULL
 * past the end. A push or a pop moves what a later index names — the same
 * contract `BTreeMap`'s `key_at` carries. */
void *busty_deque_at(void *dp, size_t i) {
    busty_deque *d = (busty_deque *)dp;
    if (d == NULL || i >= d->len || d->esize == 0) {
        return NULL;
    }
    return (void *)busty_deque_slot(d, i);
}

/* ------------------------------------------------------- CPU feature query */

/* `is_x86_feature_detected!("…")`'s leaf: `feature` is the id `busty_syntax`
 * attaches to the literal, and the answer is whether the machine this binary is
 * *running* on has it, which is a question only `cpuid` can answer.
 *
 * The ids match `CPU_FEATURES` in `crates/busty-syntax/src/lib.rs`, and a corpus
 * case runs every one of them beside rustc's own answer on the same machine, so
 * a bit attached to the wrong name is a red case rather than a quiet `false`.
 *
 * The four features that describe a state the operating system has to enable —
 * `avx`, and the three that are only meaningful once it has: `avx2`, `fma`,
 * `f16c`, plus `avx512f` — are answered together with `XCR0`. A CPU can report
 * AVX2 while the kernel saves only the first 128 bits of the vector state, and
 * executing a 256-bit instruction there is a fault; `std_detect` asks the same
 * two questions and answers `false` in that case, and so does this.
 *
 * One `cpuid` per call rather than `std_detect`'s once-per-process cache: the
 * answer cannot change while the process runs, so the cache buys time and costs
 * a static, and this leaf is not on any hot path a corpus case or a judgement
 * walks. */
#if defined(__x86_64__) || defined(__i386__)
#include <cpuid.h>

static void busty_cpuid(unsigned int leaf, unsigned int subleaf, unsigned int out[4]) {
    out[0] = out[1] = out[2] = out[3] = 0;
    __get_cpuid_count(leaf, subleaf, &out[0], &out[1], &out[2], &out[3]);
}

/* The state components the OS has enabled: `xgetbv` of index 0 is only legal
 * once `OSXSAVE` says the OS supports it, which every caller checks first. */
static unsigned long long busty_xcr0(void) {
    unsigned int lo = 0;
    unsigned int hi = 0;
    __asm__ volatile("xgetbv" : "=a"(lo), "=d"(hi) : "c"(0));
    return ((unsigned long long)hi << 32) | lo;
}

static int busty_leaf1_ecx(int bit) {
    unsigned int r[4];
    busty_cpuid(1, 0, r);
    return (int)((r[2] >> bit) & 1u);
}

static int busty_leaf1_edx(int bit) {
    unsigned int r[4];
    busty_cpuid(1, 0, r);
    return (int)((r[3] >> bit) & 1u);
}

/* Leaf 7's subleaf 0 answers `cpuid`'s own maximum leaf, so a CPU older than
 * leaf 7 answers every extended bit `false` rather than reading garbage. */
static int busty_leaf7_ebx(int bit) {
    unsigned int r[4];
    unsigned int max = 0;
    busty_cpuid(0, 0, r);
    max = r[0];
    if (max < 7) {
        return 0;
    }
    busty_cpuid(7, 0, r);
    return (int)((r[1] >> bit) & 1u);
}

static int busty_leaf8000_0001_ecx(int bit) {
    unsigned int r[4];
    busty_cpuid(0x80000000u, 0, r);
    if (r[0] < 0x80000001u) {
        return 0;
    }
    busty_cpuid(0x80000001u, 0, r);
    return (int)((r[2] >> bit) & 1u);
}

/* Whether the OS enables the vector state a 256-bit register needs: `OSXSAVE`
 * and the two `XCR0` bits for XMM and YMM. */
static int busty_os_avx(void) {
    if (!busty_leaf1_ecx(27)) {
        return 0;
    }
    return (busty_xcr0() & 0x6ull) == 0x6ull;
}

static int busty_os_avx512(void) {
    if (!busty_leaf1_ecx(27)) {
        return 0;
    }
    return (busty_xcr0() & 0xe6ull) == 0xe6ull;
}

int busty_cpu_feature(unsigned int feature) {
    switch (feature) {
    case 0: return busty_leaf1_edx(25);                 /* sse */
    case 1: return busty_leaf1_edx(26);                 /* sse2 */
    case 2: return busty_leaf1_ecx(0);                  /* sse3 */
    case 3: return busty_leaf1_ecx(9);                  /* ssse3 */
    case 4: return busty_leaf1_ecx(19);                 /* sse4.1 */
    case 5: return busty_leaf1_ecx(20);                 /* sse4.2 */
    case 6: return busty_leaf1_ecx(23);                 /* popcnt */
    case 7: return busty_leaf1_ecx(25);                 /* aes */
    case 8: return busty_leaf1_ecx(1);                  /* pclmulqdq */
    case 9: return busty_leaf1_ecx(22);                 /* movbe */
    case 10: return busty_leaf1_ecx(13);                /* cmpxchg16b */
    case 11: return busty_leaf1_ecx(29) && busty_os_avx(); /* f16c */
    case 12: return busty_leaf1_ecx(28) && busty_os_avx(); /* avx */
    case 13: return busty_leaf7_ebx(5) && busty_leaf1_ecx(28) && busty_os_avx(); /* avx2 */
    case 14: return busty_leaf1_ecx(12) && busty_leaf1_ecx(28) && busty_os_avx(); /* fma */
    case 15: return busty_leaf7_ebx(3);                 /* bmi1 */
    case 16: return busty_leaf7_ebx(8);                 /* bmi2 */
    case 17: return busty_leaf1_ecx(30);                /* rdrand */
    case 18: return busty_leaf7_ebx(18);                /* rdseed */
    case 19: return busty_leaf7_ebx(29);                /* sha */
    case 20: return busty_leaf7_ebx(19);                /* adx */
    case 21: return busty_leaf8000_0001_ecx(5);         /* lzcnt */
    case 22: return busty_leaf7_ebx(16) && busty_os_avx512(); /* avx512f */
    default: return 0;
    }
}
#else
/* The query is an x86 `cpuid` and this build emits for one target: another
 * architecture has no routine here, and a program on it asks a name the macro
 * does not expand to. */
int busty_cpu_feature(unsigned int feature) {
    (void)feature;
    return 0;
}
#endif
