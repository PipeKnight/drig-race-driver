// 0x00A682A0: draw the next tempered 32-bit value, refilling the state every 624 draws.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// seed() is defined first in this file, as in the original module: the caller then knows it
// leaves ecx alone and keeps this in ecx across the reseed call.
#include "b2A.h"

enum { MT_N = 624, MT_M = 397 };

// Seeds the generator with the classic linear congruential fill (odd first word).
void Mt::seed(unsigned value)
{
    state[0] = value | 1;
    for (int i = 1; i < MT_N; i++)
        state[i] = state[i - 1] * 69069;
    index = MT_N;
}

unsigned Mt::next()
{
    unsigned y;
    if (index >= MT_N) {
        if (index == MT_N + 1)
            seed(4357);
        int k;
        for (k = 0; k < MT_N - MT_M; k++) {
            y = (state[k] & 0x80000000) | (state[k + 1] & 0x7fffffff);
            state[k] = state[k + MT_M] ^ (y >> 1) ^ mag01[y & 1];
        }
        for (; k < MT_N - 1; k++) {
            y = (state[k] & 0x80000000) | (state[k + 1] & 0x7fffffff);
            state[k] = state[k + (MT_M - MT_N)] ^ (y >> 1) ^ mag01[y & 1];
        }
        y = (state[MT_N - 1] & 0x80000000) | (state[0] & 0x7fffffff);
        state[MT_N - 1] = state[MT_M - 1] ^ (y >> 1) ^ mag01[y & 1];
        index = 0;
    }
    y = state[index++];
    y ^= y >> 11;
    y ^= (y << 7) & 0x9d2c5680;
    y ^= (y << 15) & 0xefc60000;
    y ^= y >> 18;
    return y;
}
