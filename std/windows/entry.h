#ifndef HILEN_ENTRY_H
#define HILEN_ENTRY_H

#include "abi.h"

HILEN_CALL int hilen_app_main(int argc, char **argv);
HILEN_CALL void h_test_limit(unsigned seconds);
HILEN_CALL void h_test_expect_error(void);
HILEN_CALL void h_test_complete(void);

#endif
