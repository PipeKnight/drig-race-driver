// 0x00B33680: writes a second eight-byte-channel animation's block to a stream: channel and key counts,
// the table offsets, per channel its name and semantic name, then all key times and all
// four-float values.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (90%): the original loads the write slot as [vptr+0x38] after each helper call and keeps the channel index in eax across the loop.
#include "b2E.h"

void PoseAnimation2::write(DataStream* s)
{
    if (Animation::write(s) == 0 && s->begin_block(&g_pose2_block_end) == 0) {
        NameChannelBlock* b = block();
        s->write(&g_type_word, &b->count, 1);
        s->write(&g_type_word, &b->key_count, 1);
        int off = (char*)b->channels - (char*)b;
        s->write(&g_type_word, &off, 1);
        off = (char*)b->times - (char*)b;
        s->write(&g_type_word, &off, 1);
        off = (char*)b->values - (char*)b;
        s->write(&g_type_word, &off, 1);
        for (unsigned i = 0; i < b->count; ++i) {
            NameChannel* c = &b->channels[i];
            off = neon_strlen(c->target.c_str());
            s->write(&g_type_word, &off, 1);
            s->write(&g_type_char, c->target.c_str(), off);
            const char* sem = transform_semantic_name(c->semantic);
            unsigned sem_len = neon_strlen(sem);
            s->write(&g_type_word, &sem_len, 1);
            s->write(&g_type_char, sem, sem_len);
        }
        for (unsigned k = 0; k < b->key_count; ++k)
            s->write(basic_type(0), &b->times[k], 1);
        for (unsigned j = 0; j < b->count * b->key_count; ++j)
            s->write(basic_type(3), &b->values[j], 1);
        s->end_block(&g_pose2_block_end);
    }
}
