// 0x00B24460: takes the database tables from the sub-chunks of a chunk: the string table,
// the records and the name pairs (payloads used in place).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

void NameDb::load(ChunkCursor cursor)
{
    do {
        switch (cursor.tag) {
        case 0x72522217:
            strings.load(cursor.child());
            break;
        case 0x7252221B:
            record_count = cursor.length / sizeof(NameRecord);
            records = (NameRecord*)cursor.data();
            break;
        case 0x7252221C:
            pair_count = cursor.length / sizeof(NamePair);
            pairs = (NamePair*)cursor.data();
            break;
        }
    } while (cursor.next());
}
