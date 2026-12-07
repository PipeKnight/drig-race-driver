// 0x00A6F950: converts an animation packet into another packet class: finds the conversion for
// the source's class and the target class, parks the source under a temporary name, creates the
// target object under the source's old name and copies the packet into it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"
#include <malloc.h>

// One supported conversion: source class, target class and the copy routine.
struct Conversion {
    const ClassInfo* from;
    const ClassInfo* to;
    void (*convert)(EngineObject* from, EngineObject* to);
    Conversion(const ClassInfo* f, const ClassInfo* t, void (*c)(EngineObject*, EngineObject*))
        : from(f), to(t), convert(c) {}
};

EngineObject* convert_anim_packet(EngineObject* source, const ClassInfo* target)
{
    static const Conversion conversions[12] = {
        Conversion(&anim_packet_class_a, &anim_packet_class_b, copy_anim_packet),
        Conversion(&anim_packet_class_a, &anim_packet_class_c, copy_anim_packet),
        Conversion(&anim_packet_class_a, &anim_packet_class_d, copy_anim_packet),
        Conversion(&anim_packet_class_c, &anim_packet_class_a, copy_anim_packet),
        Conversion(&anim_packet_class_c, &anim_packet_class_b, copy_anim_packet),
        Conversion(&anim_packet_class_c, &anim_packet_class_d, copy_anim_packet),
        Conversion(&anim_packet_class_b, &anim_packet_class_a, copy_anim_packet),
        Conversion(&anim_packet_class_b, &anim_packet_class_c, copy_anim_packet),
        Conversion(&anim_packet_class_b, &anim_packet_class_d, copy_anim_packet),
        Conversion(&anim_packet_class_d, &anim_packet_class_c, copy_anim_packet),
        Conversion(&anim_packet_class_d, &anim_packet_class_a, copy_anim_packet),
        Conversion(&anim_packet_class_d, &anim_packet_class_b, copy_anim_packet),
    };
    const Conversion* conversion = conversions;
    for (unsigned i = 0; i < 12; ++i, ++conversion) {
        if (source->is_a(conversion->from) && conversion->to == target) {
            int length = neon_strlen(source->name) + 1;
            char* name = static_cast<char*>(_alloca(length));
            str_copy(name, source->name, length);
            source->set_name("tmp_animPacket");
            ObjectFactory* factory = source->factory;
            EngineObject* result = factory->create(conversion->to, name, 0);
            if (!result || !result->is_a(&anim_packet_class))
                result = 0;
            factory->add(result);
            conversion->convert(source, result);
            return result;
        }
    }
    return 0;
}
