#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void math_rt_write_text(const char *text) {
    fputs(text, stdout);
}

void math_rt_write_real(double value) {
    if (isnan(value)) {
        fputs("nan", stdout);
        return;
    }
    if (isinf(value)) {
        fputs(value > 0 ? "inf" : "-inf", stdout);
        return;
    }
    /* A zero can carry a minus, like the result of -1 * 0. In math a zero
       has no sign, so it prints as 0. */
    if (value == 0) {
        fputs("0", stdout);
        return;
    }
    /* 17 digits always read back as the same double. Fewer are tried first,
       so 0.1 prints as 0.1 and not as 0.10000000000000001. */
    char text[32];
    int digits = 1;
    for (; digits < 17; digits++) {
        snprintf(text, sizeof text, "%.*e", digits - 1, value);
        if (strtod(text, NULL) == value) {
            break;
        }
    }
    snprintf(text, sizeof text, "%.*e", digits - 1, value);
    int exponent = atoi(strchr(text, 'e') + 1);
    /* Plain %g would print 100 as 1e+02, so the exponent form is kept for
       very big and very small numbers only. */
    if (exponent < -5 || exponent >= 17) {
        fputs(text, stdout);
        return;
    }
    int decimals = digits - 1 - exponent;
    printf("%.*f", decimals > 0 ? decimals : 0, value);
}

void math_rt_print_real(double value) {
    math_rt_write_real(value);
    putchar('\n');
}
