// 0x00B2D9D0: reads a length-prefixed name from a stream into an animation name.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"
#include <malloc.h>

void __stdcall read_anim_name(DataStream* s, AnimName* name)
{
    unsigned len;
    s->read(&g_type_word, &len, 1);
    char* text = (char*)_alloca(len + 1);
    s->read(&g_type_char, text, len);
    text[len] = 0;
    *name = text;
}
