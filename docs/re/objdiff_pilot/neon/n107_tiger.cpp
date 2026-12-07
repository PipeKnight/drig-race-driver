// 0x00A65D40-0x00A66613: LibTomCrypt's Tiger hash (public domain): the round, pass and key
// schedule helpers, the block compression, and the public process/done entry points. The
// static helpers take register arguments, so the whole file is one unit.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy: tiger_round 99.22% (one push of a known zero; S-box offsets need relocation addends),
// pass 93.77% and tiger_compress 95.13% (the original passes mul to pass in ebx, not on the stack).
#include "b1A.h"
struct hash_state { struct tiger_state tiger; };

#define CONST64(n) n##ui64
#define byte(x, n) ((unsigned char)((x) >> (8 * (n))))
#define LOAD64L(x, y) \
    { x = (((ulong64)((y)[7] & 255)) << 56) | (((ulong64)((y)[6] & 255)) << 48) | \
          (((ulong64)((y)[5] & 255)) << 40) | (((ulong64)((y)[4] & 255)) << 32) | \
          (((ulong64)((y)[3] & 255)) << 24) | (((ulong64)((y)[2] & 255)) << 16) | \
          (((ulong64)((y)[1] & 255)) << 8) | (((ulong64)((y)[0] & 255))); }
#define STORE64L(x, y) \
    { (y)[7] = (unsigned char)(((x) >> 56) & 255); (y)[6] = (unsigned char)(((x) >> 48) & 255); \
      (y)[5] = (unsigned char)(((x) >> 40) & 255); (y)[4] = (unsigned char)(((x) >> 32) & 255); \
      (y)[3] = (unsigned char)(((x) >> 24) & 255); (y)[2] = (unsigned char)(((x) >> 16) & 255); \
      (y)[1] = (unsigned char)(((x) >> 8) & 255); (y)[0] = (unsigned char)((x) & 255); }

#ifdef __cplusplus
extern "C" {
#endif
extern const ulong64 tiger_table[4 * 256]; // 0xD2EFA0: the four S-boxes
#define t1 (tiger_table)
#define t2 (tiger_table + 256)
#define t3 (tiger_table + 256 * 2)
#define t4 (tiger_table + 256 * 3)

// One round: mixes x into c, then a and b through the S-boxes, and scales b by mul.
static void tiger_round(ulong64* a, ulong64* b, ulong64* c, ulong64 x, int mul)
{
    ulong64 tmp;
    tmp = (*c ^= x);
    *a -= t1[byte(tmp, 0)] ^ t2[byte(tmp, 2)] ^ t3[byte(tmp, 4)] ^ t4[byte(tmp, 6)];
    tmp = (*b += t4[byte(tmp, 1)] ^ t3[byte(tmp, 3)] ^ t2[byte(tmp, 5)] ^ t1[byte(tmp, 7)]);
    switch (mul) {
    case 5: *b = tmp * 5; break;
    case 7: *b = tmp * 7; break;
    case 9: *b = tmp * 9; break;
    }
}

// Eight rounds over the eight message words.
static void pass(ulong64* a, ulong64* b, ulong64* c, ulong64* x, int mul)
{
    tiger_round(a, b, c, x[0], mul);
    tiger_round(b, c, a, x[1], mul);
    tiger_round(c, a, b, x[2], mul);
    tiger_round(a, b, c, x[3], mul);
    tiger_round(b, c, a, x[4], mul);
    tiger_round(c, a, b, x[5], mul);
    tiger_round(a, b, c, x[6], mul);
    tiger_round(b, c, a, x[7], mul);
}

// Rewrites the message words between passes.
static void key_schedule(ulong64* x)
{
    x[0] -= x[7] ^ CONST64(0xA5A5A5A5A5A5A5A5);
    x[1] ^= x[0];
    x[2] += x[1];
    x[3] -= x[2] ^ ((~x[1]) << 19);
    x[4] ^= x[3];
    x[5] += x[4];
    x[6] -= x[5] ^ ((~x[4]) >> 23);
    x[7] ^= x[6];
    x[0] += x[7];
    x[1] -= x[0] ^ ((~x[7]) << 19);
    x[2] ^= x[1];
    x[3] += x[2];
    x[4] -= x[3] ^ ((~x[2]) >> 23);
    x[5] ^= x[4];
    x[6] += x[5];
    x[7] -= x[6] ^ CONST64(0x0123456789ABCDEF);
}

static int tiger_compress(hash_state* md, unsigned char* buf)
{
    ulong64 a, b, c, x[8];
    unsigned long i;
    for (i = 0; i < 8; i++) {
        LOAD64L(x[i], &buf[8 * i]);
    }
    a = md->tiger.state[0];
    b = md->tiger.state[1];
    c = md->tiger.state[2];
    pass(&a, &b, &c, x, 5);
    key_schedule(x);
    pass(&c, &a, &b, x, 7);
    key_schedule(x);
    pass(&b, &c, &a, x, 9);
    md->tiger.state[0] = a ^ md->tiger.state[0];
    md->tiger.state[1] = b - md->tiger.state[1];
    md->tiger.state[2] = c + md->tiger.state[2];
    return CRYPT_OK;
}

int tiger_process(hash_state* md, const unsigned char* in, unsigned long inlen)
{
    unsigned long n;
    int err;
    if (md->tiger.curlen > sizeof(md->tiger.buf))
        return CRYPT_INVALID_ARG;
    while (inlen > 0) {
        if (md->tiger.curlen == 0 && inlen >= 64) {
            if ((err = tiger_compress(md, (unsigned char*)in)) != CRYPT_OK)
                return err;
            md->tiger.length += 64 * 8;
            in += 64;
            inlen -= 64;
        } else {
            n = inlen < (64 - md->tiger.curlen) ? inlen : (64 - md->tiger.curlen);
            memcpy(md->tiger.buf + md->tiger.curlen, in, (size_t)n);
            md->tiger.curlen += n;
            in += n;
            inlen -= n;
            if (md->tiger.curlen == 64) {
                if ((err = tiger_compress(md, md->tiger.buf)) != CRYPT_OK)
                    return err;
                md->tiger.length += 8 * 64;
                md->tiger.curlen = 0;
            }
        }
    }
    return CRYPT_OK;
}

int tiger_done(hash_state* md, unsigned char* out)
{
    if (md->tiger.curlen >= sizeof(md->tiger.buf))
        return CRYPT_INVALID_ARG;
    md->tiger.length += md->tiger.curlen * 8;
    md->tiger.buf[md->tiger.curlen++] = (unsigned char)0x01;
    if (md->tiger.curlen > 56) {
        while (md->tiger.curlen < 64)
            md->tiger.buf[md->tiger.curlen++] = (unsigned char)0;
        tiger_compress(md, md->tiger.buf);
        md->tiger.curlen = 0;
    }
    while (md->tiger.curlen < 56)
        md->tiger.buf[md->tiger.curlen++] = (unsigned char)0;
    STORE64L(md->tiger.length, md->tiger.buf + 56);
    tiger_compress(md, md->tiger.buf);
    STORE64L(md->tiger.state[0], &out[0]);
    STORE64L(md->tiger.state[1], &out[8]);
    STORE64L(md->tiger.state[2], &out[16]);
    return CRYPT_OK;
}
#ifdef __cplusplus
} // extern "C"
#endif
