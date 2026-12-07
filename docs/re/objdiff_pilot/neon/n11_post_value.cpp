// 0xB26A10: posts an integer through the global dispatcher, wrapped in a
// stack callback. Its exception handler is shared (identical-code folded)
// with Dispatcher::dispatch_value, so that one relocation keeps the other name.
#include "neon.h"

int neon_dispatch(int a, int b, Callback* callback); // 0xB9A1B0

struct PostedValue : Callback {
    int value;
    PostedValue(int v) : value(v) {}
    virtual void invoke();
};

int post_value(int a, int b, int value)
{
    PostedValue callback(value);
    return neon_dispatch(a, b, &callback);
}
