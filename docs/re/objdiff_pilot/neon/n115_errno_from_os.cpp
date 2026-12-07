// 0x00A67020: map an operating-system error code to a Neon errno value.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (0%): code bytes identical; the reference function ends before its jump tables, the candidate keeps them.
#include "b1A.h"

int neon_errno_from_os(int os_error)
{
    switch (os_error) {
    case 0: return 0;
    case 5: return 1;
    case 6: return 0x57;
    case 2: case 3: case 123: return 2;
    case 183: return 0x11;
    case 4: return 0x18;
    case 32: case 33: return 0xd;
    case 16: return 0x42;
    case 39: case 112: return 0x1c;
    case 19: return 0x1e;
    case 25: return 0x1d;
    case 23: return 5;
    case 111: return 0x3f;
    case 26: return 6;
    case 8: return 0xc;
    default: return 0x58;
    }
}
