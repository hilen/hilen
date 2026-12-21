#undef R
#undef P
#define K hl_sha256_constants
#include "sha256.c"
#undef K
#undef SHR
#undef ROTR
#undef S0
#undef S1
#undef S2
#undef S3
#define K hl_sha512_constants
#include "sha512.c"
#undef K
#undef FOR
#define hash_reduce ed25519_hash_reduce
#include "optional/monocypher-ed25519.c"
#undef hash_reduce
#include "crypto.c"
