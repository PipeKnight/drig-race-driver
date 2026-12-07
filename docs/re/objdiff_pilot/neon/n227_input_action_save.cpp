// 0x00ADA7E0: writes an input action and its axis bindings to the XML writer.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include <vector>

// Declared here rather than through b1B.h: neon.h defines XmlWriter without these methods.
struct XmlWriter {
    int attribute(const char* name, const char* value); // 0xA68B00
    int element_begin(const char* name);                // 0xA688C0
    int element_end();                                  // 0xA68990
};
struct CountScope { int count; int link; CountScope(); ~CountScope(); }; // 0xA94820/0xA948B0

struct InputBindingNode {
    int save(XmlWriter* writer); // 0xADA440
};

struct InputAction {
    char pad0[0xC];
    const char* name;                         // +0x0C
    std::vector<InputBindingNode*> bindings;  // +0x10
    InputBindingNode* binding(unsigned i) { return i < bindings.size() ? *(bindings.begin() + i) : 0; }
    int save(XmlWriter* writer);
};

int InputAction::save(XmlWriter* writer)
{
    CountScope scope;
    writer->attribute("actionName", name);
    unsigned count = bindings.size();
    for (unsigned i = 0; i < count; ++i) {
        writer->element_begin("Axis");
        binding(i)->save(writer);
        writer->element_end();
    }
    return scope.count;
}
