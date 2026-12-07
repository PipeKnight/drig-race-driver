// 0x00AB48B0: one of three 16-byte channel records of a platform object by
// index; any index but 1 and 2 picks the first.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).

struct ChannelRecord
{
    int words[4];
};

class ChannelSet
{
public:
    ChannelRecord* channel(int index);

    int header[5];
    ChannelRecord first;  // +0x14
    ChannelRecord second; // +0x24
    ChannelRecord third;  // +0x34
};

ChannelRecord* ChannelSet::channel(int index)
{
    switch (index)
    {
    case 0:
        return &first;
    case 1:
        return &second;
    case 2:
        return &third;
    }
    return &first;
}
