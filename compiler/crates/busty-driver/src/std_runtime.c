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

/* The buffer `sprintf`-style writers below fill: a plain decimal of the
 * largest finite double is 309 digits plus a sign and a point; 400 covers
 * every spelling both shapes take. */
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
} busty_spec;

/* The most fraction digits the leaves lay out; `snprintf` below is given this
 * much room per number. rustc allows any precision, and past this the exact
 * decimal of a double is still finite, but no case this build writes asks for
 * more than a few dozen. */
#define BUSTY_SPEC_PRECISION 400

/* The room one number's own digits take: the 309 of a finite double's integer
 * part, plus the fraction cap above, plus a point. */
#define BUSTY_SPEC_DIGITS (BUSTY_SPEC_PRECISION + 400)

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
 * zeros between the prefix and the body rather than fill on one side, and it
 * answers only when the format named no alignment, because an explicit
 * alignment and `{:0N}` are two different requests — rustc's rule, and the one
 * that makes `{:08}` on -5 spell `-0000005` while `{:>08}` pads as a string.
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

/* A whole number at the placeholder's flags: `magnitude` with `negative` its
 * sign. A radix other than ten is printed as an unsigned value — rustc's
 * `LowerHex` on a signed integer writes the type's two's complement — so a
 * caller passing one passes `negative` clear and the value already read at the
 * type's own width. */
static const char *busty_spec_integer(uint64_t magnitude, int negative, const busty_spec *spec, size_t *out_len) {
    char digits[72];
    size_t ndigits = 0;
    const char *body = busty_spec_digits(magnitude, spec, digits, &ndigits);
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
 * `pad_integral` has no use for it, so `{:.2}` on 5 is `5`. */
const char *busty_fmt_i64_spec(int64_t value, size_t *out_len, const busty_spec *spec) {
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
static size_t busty_spec_float_body(double mag, int is_f32, const busty_spec *spec, int debug, char *out) {
    int precision = spec->precision;
    if (precision > BUSTY_SPEC_PRECISION) {
        precision = BUSTY_SPEC_PRECISION;
    }
    if (spec->exp) {
        char letter = spec->upper ? 'E' : 'e';
        size_t at = 0;
        if (precision >= 0) {
            int written = snprintf(out, BUSTY_SPEC_DIGITS, "%.*e", precision, mag);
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
        int written = snprintf(out, BUSTY_SPEC_DIGITS, "%.*f", precision, mag);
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
    char body[BUSTY_SPEC_DIGITS];
    if (isnan(value)) {
        memcpy(body, "NaN", 3);
        return busty_spec_pad("", 0, body, 3, 3, spec, 1, 1, out_len);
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
        return busty_spec_pad(prefix, prefix_len, body, 3, prefix_len + 3, spec, 1, 1, out_len);
    }
    size_t body_len = busty_spec_float_body(signbit(value) ? -value : value, is_f32, spec, spec->debug, body);
    return busty_spec_pad(prefix, prefix_len, body, body_len, prefix_len + body_len, spec, 1, 1, out_len);
}

/* `f64` at a placeholder's flags. */
const char *busty_fmt_f64_spec(const double *value, size_t *out_len, const busty_spec *spec) {
    return busty_spec_float(*value, 0, spec, out_len);
}

/* `f32` at a placeholder's flags. */
const char *busty_fmt_f32_spec(const float *value, size_t *out_len, const busty_spec *spec) {
    return busty_spec_float((double)*value, 1, spec, out_len);
}

/* The bytes a `{:?}` string writes: a quote, `text` with rustc's `escape_debug`
 * escapes, a quote. Answers in a fresh block with its length in `*out_len`. */
static const char *busty_spec_str_quoted(const char *text, size_t len, size_t *out_len) {
    /* Every byte can become `\u{XX}` — six — and the quotes are two. */
    size_t cap = len * 6 + 2;
    char *out = (char *)busty_std_alloc(cap);
    size_t at = 0;
    out[at++] = '"';
    for (size_t i = 0; i < len; i++) {
        unsigned char byte = (unsigned char)text[i];
        switch (byte) {
            case '"': out[at++] = '\\'; out[at++] = '"'; break;
            case '\\': out[at++] = '\\'; out[at++] = '\\'; break;
            case '\n': out[at++] = '\\'; out[at++] = 'n'; break;
            case '\t': out[at++] = '\\'; out[at++] = 't'; break;
            case '\r': out[at++] = '\\'; out[at++] = 'r'; break;
            case 0: out[at++] = '\\'; out[at++] = '0'; break;
            default:
                if (byte < 32 || byte == 127) {
                    out[at++] = '\\';
                    out[at++] = 'u';
                    out[at++] = '{';
                    at += (size_t)snprintf(out + at, 8, "%x", byte);
                    out[at++] = '}';
                } else {
                    out[at++] = (char)byte;
                }
                break;
        }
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

/* `str::trim`: the trimmed text's data and length — a view into the input,
 * nothing copied. *out_len receives the length. The whitespace set is ASCII
 * (space, tab, newline, carriage return, vertical tab, form feed), which is
 * what rustc's `trim` strips for the ASCII inputs this build writes; full
 * Unicode whitespace needs decoding the runtime does not do. */
const char *busty_str_trim(
    const char *text,
    size_t text_len,
    size_t *out_len,
    size_t unused
) {
    (void)unused;
    size_t lo = 0;
    size_t hi = text_len;
    while (lo < hi) {
        char c = text[lo];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f') {
            lo++;
        } else {
            break;
        }
    }
    while (hi > lo) {
        char c = text[hi - 1];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f') {
            hi--;
        } else {
            break;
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

/* A `BTreeMap`, as a sorted array: `kind` is the key's scalar width in bytes
 * (`BTreeMap` over a `bool`/`char`/integer key) or 0 for a `&str` key, whose
 * content orders it. Ordering is `memcmp` over the key bytes for a scalar
 * width — little-endian signed integers do not order by their bytes, so a
 * signed key's width carries a sign flag in its top bit, set by the compiler
 * (`kind` is width, or width | 0x80 for a signed key), and the comparison
 * flips the sign bit of the first byte before comparing, which is the byte
 * order of a two's-complement value read big-endian. A `&str` orders by its
 * bytes, then by length, which is rustc's `str` order. */
typedef struct {
    size_t len;
    size_t cap;
    size_t ksize;
    size_t vsize;
    size_t kind;
    unsigned char *keys;
    unsigned char *vals;
} busty_btree;

static int busty_btree_cmp_scalar(const unsigned char *a, const unsigned char *b, size_t width, int is_signed) {
    if (!is_signed) {
        return memcmp(a, b, width);
    }
    for (size_t i = width; i-- > 0;) {
        unsigned char ua = a[i];
        unsigned char ub = b[i];
        if (i == width - 1) {
            ua = (unsigned char)(ua ^ 0x80u);
            ub = (unsigned char)(ub ^ 0x80u);
        }
        if (ua != ub) {
            return ua < ub ? -1 : 1;
        }
    }
    return 0;
}

static int busty_btree_cmp(const busty_btree *m, const unsigned char *a, const unsigned char *b) {
    if (m->kind == 0) {
        const char *pa = NULL;
        const char *pb = NULL;
        size_t la = 0;
        size_t lb = 0;
        memcpy(&pa, a, sizeof pa);
        memcpy(&la, (const unsigned char *)a + sizeof pa, sizeof la);
        memcpy(&pb, b, sizeof pb);
        memcpy(&lb, (const unsigned char *)b + sizeof pb, sizeof lb);
        size_t n = la < lb ? la : lb;
        int c = n == 0 ? 0 : memcmp(pa, pb, n);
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
    return busty_btree_cmp_scalar(a, b, width, is_signed);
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

void *busty_btree_new(size_t ksize, size_t vsize, size_t kind) {
    busty_btree *m = (busty_btree *)busty_std_alloc(sizeof(busty_btree));
    m->len = 0;
    m->cap = 0;
    m->ksize = ksize;
    m->vsize = vsize;
    m->kind = kind;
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
    m->vals = (unsigned char *)realloc(m->vals, cap * m->vsize);
    if (m->vals == NULL) {
        busty_std_oom();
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
        if (old != NULL) {
            memcpy(old, m->vals + at * m->vsize, m->vsize);
        }
        memcpy(m->vals + at * m->vsize, value, m->vsize);
        return 1;
    }
    busty_btree_grow(m, m->len + 1);
    memmove(m->keys + (at + 1) * m->ksize, m->keys + at * m->ksize, (m->len - at) * m->ksize);
    memmove(m->vals + (at + 1) * m->vsize, m->vals + at * m->vsize, (m->len - at) * m->vsize);
    memcpy(m->keys + at * m->ksize, key, m->ksize);
    memcpy(m->vals + at * m->vsize, value, m->vsize);
    m->len++;
    return 0;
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
    if (old != NULL) {
        memcpy(old, m->vals + at * m->vsize, m->vsize);
    }
    memmove(m->keys + at * m->ksize, m->keys + (at + 1) * m->ksize, (m->len - at - 1) * m->ksize);
    memmove(m->vals + at * m->vsize, m->vals + (at + 1) * m->vsize, (m->len - at - 1) * m->vsize);
    m->len--;
    return 1;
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

void *busty_btree_val_at(void *mp, size_t i) {
    busty_btree *m = (busty_btree *)mp;
    if (m == NULL || i >= m->len) {
        return NULL;
    }
    return (void *)(m->vals + i * m->vsize);
}
