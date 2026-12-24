# Run by `cargo xtask --test-natron`, which sets OPENDEFOCUS_REPO and OPENDEFOCUS_NATRON_OUT.
import os
import sys

repo = os.environ["OPENDEFOCUS_REPO"]
sc = os.path.join(repo, "test", "images", "scenes", "occlusion") + "/"
out = os.environ["OPENDEFOCUS_NATRON_OUT"]
read = app1.createNode("fr.inria.openfx.ReadOIIO")
read.getParam("filename").setValue(sc + "color.exr")
depth = app1.createNode("fr.inria.openfx.ReadOIIO")
depth.getParam("filename").setValue(sc + "coc.exr")
node = app1.createNode("org.opendefocus.OpenDefocus")
node.connectInput(0, read)
node.connectInput(1, depth)
for n, v in [
    ("defocusMode", 1),
    ("math", 2),
    ("maxSize", 24.0),
    ("cameraMaxSize", 24.0),
    ("quality", 0),
]:
    p = node.getParam(n)
    print("SET", n, v, p is not None)
    p.setValue(v)
w = app1.createNode("fr.inria.openfx.WriteOIIO")
w.getParam("filename").setValue(out)
bd = w.getParam("bitDepth")
bd.setValue(7)
print("BITDEPTH", bd.getOptions() if bd else None)
w.connectInput(0, node)
app1.render(w, 1, 1)

# OpenDefocus Layered with the same picture at the back, and one in front with one depth.
front = app1.createNode("fr.inria.openfx.ReadOIIO")
front.getParam("filename").setValue(
    os.path.join(repo, "test", "images", "scenes", "alpha_edges", "color.exr")
)
layered = app1.createNode("org.opendefocus.OpenDefocusLayered")
layered.connectInput(0, read)
layered.connectInput(1, depth)
layered.connectInput(2, front)
for n, v in [
    ("math", 2),
    ("maxSize", 24.0),
    ("cameraMaxSize", 24.0),
    ("quality", 0),
    ("layer2Depth", 8.0),
]:
    layered.getParam(n).setValue(v)
w2 = app1.createNode("fr.inria.openfx.WriteOIIO")
w2.getParam("filename").setValue(os.environ["OPENDEFOCUS_NATRON_LAYERED_OUT"])
w2.getParam("bitDepth").setValue(7)
w2.connectInput(0, layered)
app1.render(w2, 1, 1)

# A project saved by v0.4.0 holds a Gamma value, which the plugin no longer has. Natron saves changed
# values only, so changing Size Multiplier and renaming it in the file gives such a project, in which
# Size Multiplier is back at its default. It must open and render like the project above.
project = os.environ["OPENDEFOCUS_NATRON_PROJECT"]
node.getParam("sizeMultiplier").setValue(2.0)
w.getParam("filename").setValue(os.environ["OPENDEFOCUS_NATRON_PROJECT_OUT"])
writer = w.getScriptName()
print("SAVED", app1.saveProject(project))
with open(project, encoding="utf-8") as saved:
    text = saved.read()
if "sizeMultiplier" not in text:
    raise SystemExit("The project does not hold the changed Size Multiplier")
with open(project, "w", encoding="utf-8") as saved:
    saved.write(text.replace("sizeMultiplier", "gamma"))
app2 = app1.loadProject(project)
app2.render(app2.getNode(writer), 1, 1)
print("DONE")
sys.stdout.flush()
quit()
