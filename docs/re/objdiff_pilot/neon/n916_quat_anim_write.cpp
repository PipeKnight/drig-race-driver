// 0x00B32990: writes a four-float animation's channel block to a stream: the channel count and
// table offset, then per channel its name, semantic name, key count, array offsets and keys
// (the layout of 0x00B2D0A0 with one four-float element per key).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (90%): inside the loops ours precomputes the write slot address (vptr+0x38) before the
// argument calls where the original loads [vptr+0x38] after them; ebx and ebp are swapped.
#include "b2E.h"

void QuatAnimation::write(DataStream* s)
{
    int result = Animation::write(s);
    if (result == 0)
        result = s->begin_block(&g_quat_block_end);
    if (result == 0) {
        ChannelBlock<QuatChannel>* b = block();
        s->write(&g_type_word, b, 1);
        int off = (char*)b->channels - (char*)b;
        s->write(&g_type_word, &off, 1);
        for (unsigned i = 0; i < b->count; ++i) {
            QuatChannel& c = b->channels[i];
            unsigned len = neon_strlen(c.target.c_str());
            s->write(&g_type_word, &len, 1);
            s->write(&g_type_char, c.target.c_str(), len);
            const char* sem = transform_semantic_name(c.semantic);
            unsigned sem_len = neon_strlen(sem);
            s->write(&g_type_word, &sem_len, 1);
            s->write(&g_type_char, sem, sem_len);
            s->write(basic_type(4), &c.key_count, 1);
            off = (char*)c.times - (char*)b;
            s->write(&g_type_word, &off, 1);
            off = (char*)c.values - (char*)b;
            s->write(&g_type_word, &off, 1);
            for (unsigned k = 0; k < c.key_count; ++k) {
                s->write(basic_type(0), &c.times[k], 1);
                s->write(basic_type(3), &c.values[k], 1);
            }
        }
        s->end_block(&g_quat_block_end);
    }
}
