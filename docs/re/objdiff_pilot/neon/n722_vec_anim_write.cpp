// 0x00B2EC30: writes a vector animation's channel block to a stream: the channel count and
// table offset, then per channel its name, semantic name, key count, array offsets and keys
// (the same layout as 0x00B2D0A0 with five-float keys).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (87%): the original loads the write slot as [vptr+0x38] after the helper call
// instead of precomputing vptr+0x38; ebx and ebp are swapped.
#include "b2C.h"

void VecAnimation::write(DataStream* s)
{
    if (Animation::write(s) == 0 && s->begin_block(&g_vec_block_end) == 0) {
        ChannelBlock<VecChannel>* b = block();
        s->write(&g_type_word, b, 1);
        int off = (char*)b->channels - (char*)b;
        s->write(&g_type_word, &off, 1);
        for (unsigned i = 0; i < b->count; ++i) {
            VecChannel& c = b->channels[i];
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
                s->write(basic_type(0), c.values[k], 5);
            }
        }
        s->end_block(&g_vec_block_end);
    }
}
