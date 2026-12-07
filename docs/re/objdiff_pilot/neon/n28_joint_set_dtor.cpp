// 0xB30130: destructor of a physics object that owns a range-addressed list at +0x08;
// it removes every entry (from 0, count -1 = all) before the base destructor runs.
struct EntryList {
    int count;
    void remove(int first, int count);               // 0xB2F8E0
};

class PhysComponent {
public:
    virtual ~PhysComponent();                        // 0xB36190
    int owner;                                       // +0x04
};

class JointSet : public PhysComponent {
public:
    EntryList joints;                                // +0x08
    virtual ~JointSet();
};

JointSet::~JointSet()
{
    joints.remove(0, -1);
}
