// 0xA93B20: long division of two big integers (Knuth's algorithm D on
// 16-bit digits, with the normalised operands on the stack).
#include "neon.h"
#include <malloc.h>
#include <stdlib.h>

int BigInt::divide(const BigInt& num, const BigInt& den, BigInt& quot, BigInt& rem)
{
    if (!words)
        return neon_error(12, "Internal buffer is null");

    int nn = ((unsigned)abs(num.bits) - 1 >> 4) + 1;
    int dn = ((unsigned)abs(den.bits) - 1 >> 4) + 1;

    if (dn == 1) {
        unsigned carry = 0;
        for (int i = nn - 1; i >= 0; --i) {
            quot.words[i] = (unsigned short)((num.words[i] + (carry << 16)) / den.words[0]);
            carry = (carry << 16) + (num.words[i] - quot.words[i] * den.words[0]);
        }
        rem.words[0] = (unsigned short)carry;
        if (rem.equals(den))
            rem.clear();
        return 0;
    } else {
        int shift = leading_zeros(den.words[dn - 1]);
        unsigned short* d = (unsigned short*)_alloca(dn * 2);
        for (int i = dn - 1; i > 0; --i)
            d[i] = (unsigned short)(den.words[i] << shift | den.words[i - 1] >> (16 - shift));
        d[0] = (unsigned short)(den.words[0] << shift);

        unsigned short* n = (unsigned short*)_alloca(nn * 2 + 2);
        n[nn] = (unsigned short)(num.words[nn - 1] >> (16 - shift));
        for (int i = nn - 1; i > 0; --i)
            n[i] = (unsigned short)(num.words[i] << shift | num.words[i - 1] >> (16 - shift));
        n[0] = (unsigned short)(num.words[0] << shift);

        for (int j = nn - dn; j >= 0; --j) {
            unsigned dtop = d[dn - 1];
            unsigned short* top = &n[j + dn];
            unsigned hi = top[0] << 16;
            unsigned lo = top[-1];
            unsigned qhat = (lo + hi) / dtop;
            unsigned rhat = lo - dtop * qhat + hi;
            do {
                if (qhat < 0x10000 && d[dn - 2] * qhat <= (rhat << 16) + n[j + dn - 2])
                    break;
                rhat += dtop;
                --qhat;
            } while (rhat < 0x10000);

            int borrow = 0;
            for (int i = 0; i < dn; ++i) {
                unsigned p = d[i] * qhat;
                int t = n[j + i] - (p & 0xFFFF) - borrow;
                n[j + i] = (unsigned short)t;
                borrow = (p >> 16) - (t >> 16);
            }
            int t = *top - borrow;
            *top = (unsigned short)t;
            quot.words[j] = (unsigned short)qhat;
            if (t < 0) {
                --quot.words[j];
                int carry = 0;
                for (int i = 0; i < dn; ++i) {
                    int s = n[j + i] + (d[i] + carry);
                    n[j + i] = (unsigned short)s;
                    carry = s >> 16;
                }
                *top = n[j + carry + dn];
            }
        }

        for (int i = 0; i < dn; ++i)
            rem.words[i] = (unsigned short)(n[i] >> shift | n[i + 1] << (16 - shift));
        if (rem.equals(den))
            rem.clear();
        return 0;
    }
}
