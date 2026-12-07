// 0x00A671B0: format a Neon error message, pass it to the error hook and print a report block if
// the hook does not take it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1A.h"
#include <malloc.h>
#include <stdarg.h>

int neon_report(const char* file, int line, const char* function, int err, const char* format, ...)
{
    if (err == 0)
        return 0;
    const char* message = "";
    va_list args;
    va_start(args, format);
    int size = _vsnprintf(0, 0, format, args);
    if (size >= 0) {
        size++;
        if (size > 0x400)
            size = 0x400;
        char* buf = (char*)_alloca(size);
        if (buf) {
            message = buf;
            _vsnprintf(buf, size, format, args);
            buf[size - 1] = 0;
        }
    }
    if (!neon_error_hook(err, message, file, line, function)) {
        debug_print("\n--- Neon Errno ----------------------------------------------------\n");
        debug_print("%s(%d)\n", file, line);
        debug_print("Function : %s()\n", function);
        debug_print("Message  : %s (err=%d)\n", message, err);
        debug_print("-------------------------------------------------------------------\n\n");
    }
    return err;
}
