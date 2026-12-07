// 0xB82C90: reverses the byte order of a signed 64-bit word. The masks are unsigned long long:
// with signed masks VC8 schedules the left-shift half first (170 B, 31%); unsigned masks give
// the original order, right-shift half through __allshr first.
#include "b2G.h"

__int64 swap_bytes64(__int64 v)
{
    return (v << 56) | ((v & 0xFF00ULL) << 40) | ((v & 0xFF0000ULL) << 24) | ((v & 0xFF000000ULL) << 8)
         | ((v >> 8) & 0xFF000000ULL) | ((v >> 24) & 0xFF0000ULL) | ((v >> 40) & 0xFF00ULL) | ((v >> 56) & 0xFFULL);
}
