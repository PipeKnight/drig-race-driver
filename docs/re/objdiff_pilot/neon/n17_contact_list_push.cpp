// 0x00B07CA0: std::vector<ContactPair>::push_back for an 8-byte element,
// from the VC8 standard library built with checked iterators off.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include <vector>

struct ContactPair
{
    void* first;
    void* second;
};

template class std::vector<ContactPair>;
