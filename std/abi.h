#ifndef HILEN_ABI_H
#define HILEN_ABI_H

#if defined(_WIN32) && defined(__x86_64__) && !defined(HILEN_NATIVE_DRIVER)
#define HILEN_CALL __attribute__((sysv_abi))
#else
#define HILEN_CALL
#endif

#endif
