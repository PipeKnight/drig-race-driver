// 0x00B26930: hands a temporary posted-value callback to the receiver.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (byte-identical): only linker-folded (ICF) relocations differ: the shared exception
// handler and, for the node makers, the shared node vtable keep another function's name.
#include "b1C.h"

int ValueSink::receive_value(int a, int b, int value)
{
    PostedValue callback(value);
    return receive(a, b, &callback);
}
