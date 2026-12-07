#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void math_rt_print_real(double value) {
    if (isnan(value)) {
        puts("nan");
        return;
    }
    if (isinf(value)) {
        puts(value > 0 ? "inf" : "-inf");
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
        puts(text);
        return;
    }
    int decimals = digits - 1 - exponent;
    printf("%.*f\n", decimals > 0 ? decimals : 0, value);
}
