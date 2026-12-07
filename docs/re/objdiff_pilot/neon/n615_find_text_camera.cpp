// 0x00A6D920: looks up the 2D text camera in the scene of an object's factory, holding a scene
// reference while it searches.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

EngineObject* find_text_camera(EngineObject* owner)
{
    SceneRef scene(acquire_scene(owner->factory->scene_handle, 0));
    EngineObject* camera = scene->find(text_camera_name);
    scene.reset();
    return camera;
}
