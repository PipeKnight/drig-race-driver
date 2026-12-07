// 0x00B2DA30: reads a length-prefixed transform channel name from a stream and stores the
// semantic id it names.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"
#include <malloc.h>

void __stdcall read_semantic(DataStream* s, int* semantic)
{
    unsigned len;
    s->read(&g_type_word, &len, 1);
    char* text = (char*)_alloca(len + 1);
    s->read(&g_type_char, text, len);
    text[len] = 0;
    *semantic = transform_semantic(text);
}
