"""Runs DSH's bridge in a Blender without a window, for the tests.

Blender has its graphics switched on without a window only while an engine
renders, and brushes need them, so code with brushes runs inside a render. A
file cannot be opened there.
"""

import os
import sys
import time

import bpy

path = sys.argv[sys.argv.index("--") + 1]
bridge = {"__name__": "bridge", "__file__": path}
plain = None
job = []
# Without a window, Blender itself does not note that a file was saved.
changed = [True]


class Engine(bpy.types.RenderEngine):
    bl_idname = "DSH_TEST"
    bl_label = "DSH test"
    bl_use_gpu_context = True

    def render(self, depsgraph):
        code, title = job.pop()
        job.append(plain(code, title))


def run(code, title):
    changed[0] = True
    if "brush" not in code:
        return plain(code, title)
    scene = bpy.data.scenes.new("DSH test")
    lens = bpy.data.cameras.new("DSH test")
    camera = bpy.data.objects.new("DSH test", lens)
    scene.collection.objects.link(camera)
    scene.camera, scene.render.engine = camera, Engine.bl_idname
    scene.render.resolution_x = scene.render.resolution_y = 16
    job.append((code, title))
    bpy.ops.render.render(scene=scene.name)
    # The code may have removed every object.
    bpy.data.cameras.remove(lens)
    bpy.data.scenes.remove(scene)
    return job.pop()


bpy.utils.register_class(Engine)
bpy.ops.ed.undo_push(message="Start")
with open(path, encoding="utf-8") as file:
    exec(compile(file.read(), path, "exec"), bridge)
plain, bridge["run"] = bridge["run"], run
bridge["unsaved"] = lambda: changed[0]
bpy.app.handlers.save_post.append(bpy.app.handlers.persistent(lambda *_: changed.__setitem__(0, False)))
while os.getppid() != 1:
    bridge["work"]()
    time.sleep(0.02)
