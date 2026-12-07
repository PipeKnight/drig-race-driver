// 0x00A6FCF0: waits on a kernel object; maps an abandoned wait to error 0x55, a timeout to
// code 0x3C and any other failure to the OS error code.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

int Waitable::wait(unsigned timeout)
{
    switch (WaitForSingleObject(handle, timeout)) {
    case WAIT_OBJECT_0:
        return 0;
    case WAIT_ABANDONED:
        return neon_error(0x55, "Abandoned wait on object that will never be released");
    case WAIT_TIMEOUT:
        return neon_fail(0x3C);
    default:
        return neon_fail_os(GetLastError());
    }
}
