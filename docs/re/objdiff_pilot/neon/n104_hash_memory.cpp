// 0x00A65B40: LibTomCrypt hash_memory: hashes a buffer in one go with a registered hash,
// using a temporary heap state.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (96.6%): the original returns CRYPT_MEM as mov, not lea from the null pointer; the
// descriptor field relocations carry offsets the delinked reference cannot express.
#include "b1A.h"
struct hash_state { char data[0xD0]; };
int hash_memory(int hash, const unsigned char* in, unsigned long inlen, unsigned char* out,
                unsigned long* outlen)
{
    hash_state* md;
    int err;
    if ((err = hash_is_valid(hash)) != CRYPT_OK)
        return err;
    if (*outlen < hash_descriptor[hash].hashsize)
        return CRYPT_BUFFER_OVERFLOW;
    md = (hash_state*)ltc_malloc(sizeof(hash_state));
    if (md == NULL)
        return CRYPT_MEM;
    if ((err = hash_descriptor[hash].init(md)) != CRYPT_OK)
        goto LBL_ERR;
    if ((err = hash_descriptor[hash].process(md, in, inlen)) != CRYPT_OK)
        goto LBL_ERR;
    err = hash_descriptor[hash].done(md, out);
    *outlen = hash_descriptor[hash].hashsize;
LBL_ERR:
    ltc_free(md);
    return err;
}
