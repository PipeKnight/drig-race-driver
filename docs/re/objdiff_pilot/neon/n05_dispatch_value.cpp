// 0xB27850: dispatch with a temporary callback that carries one value.
#include "neon.h"

int Dispatcher::dispatch_value(int a, int b, int value)
{
    IntCallback callback(value);
    return dispatch(a, b, &callback);
}
