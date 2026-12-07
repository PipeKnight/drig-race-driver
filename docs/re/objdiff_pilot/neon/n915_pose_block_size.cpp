// 0x00B32800: bytes of the eight-byte-channel block an animation converts to: the header, the
// channel table and one time per distinct key time, rounded up to 128, plus one four-float
// value per channel and distinct time.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99%): the original has no stack slot for the empty comparator temporary, so every frame offset differs by 4.
#define B2E_TIMESET
#include "b2E.h"

unsigned KeySource::pose_block_size()
{
    TimeSet times(TimeSet::key_compare(), (HeapAllocator<float>(g_anim_heap)));
    collect_key_times(times);
    unsigned table_end = channel_count() * 8 + 0x1C;
    unsigned time_count = times.size();
    unsigned header = (table_end + time_count * 4 + 0x7F) & ~0x7Fu;
    return channel_count() * time_count * 16 + header;
}
