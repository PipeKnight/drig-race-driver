// 0x00ADAA10: writes the action map (every input action) to the XML writer.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include <vector>

// Declared here rather than through b1B.h: neon.h defines XmlWriter without these methods.
struct XmlWriter {
    int begin();                                        // 0xA68590
    int element_begin(const char* name);                // 0xA688C0
    int element_end();                                  // 0xA68990
    int end(bool flush);                                // 0xA69180
};
struct CountScope { int count; int link; CountScope(); ~CountScope(); }; // 0xA94820/0xA948B0

struct InputAction {
    int save(XmlWriter* writer); // 0xADA7E0
};

struct ActionMap {
    virtual ~ActionMap();
    virtual InputAction* action(unsigned i);
    char pad4[0xC];
    std::vector<InputAction*> actions; // +0x10
    int save(XmlWriter* writer);
};

int ActionMap::save(XmlWriter* writer)
{
    CountScope scope;
    writer->begin();
    writer->element_begin("ActionMap");
    unsigned count = actions.size();
    for (unsigned i = 0; i < count; ++i) {
        writer->element_begin("Action");
        InputAction* entry = action(i);
        entry->save(writer);
        writer->element_end();
    }
    writer->element_end();
    writer->end(false);
    return scope.count;
}
