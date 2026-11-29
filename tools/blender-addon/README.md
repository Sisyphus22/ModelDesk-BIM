# ModelDesk BIM Link for Blender

ModelDesk BIM opens `.blend` files directly and reloads them each time they are
saved, so Blender needs no add-on to send work to ModelDesk BIM. This add-on
covers the other direction and a few conveniences:

- **Load ModelDesk BIM model**: brings in the `.glb` that ModelDesk BIM writes with
  *File > Export glTF (.glb) for Blender*. Each object keeps its ModelDesk BIM id,
  so loading again updates the same objects instead of adding copies, and
  edits saved here update the same walls, slabs, doors and windows in ModelDesk BIM.
- **Follow changes**: reloads the model whenever ModelDesk BIM exports it again.
- **Mark as Wall / Slab / Door / Window / Column…**: sets the
  `creabim_kind` custom property. ModelDesk BIM turns a marked object into that
  element, sized to fit it. Putting objects in a collection named *Walls*,
  *Slabs*, *Doors* or *Windows* (or after an IFC class such as *IfcColumn*)
  does the same without the add-on.
- **Save for ModelDesk BIM**: saves the `.blend`.

## Install

Blender 4.2 or newer: *Edit > Preferences > Get Extensions > Install from
Disk* and pick a zip of the `creabim_link` folder (`zip -r creabim_link.zip
creabim_link`). The panel is in the 3D Viewport's sidebar (N), tab
*ModelDesk BIM*.

## Round trip

1. ModelDesk BIM: *File > Export glTF (.glb) for Blender*.
2. Blender: ModelDesk BIM tab, pick the `.glb`, *Load ModelDesk BIM model*.
3. Edit, add and mark objects, then save the `.blend`.
4. ModelDesk BIM: type the `.blend` path in the File box, *File > Import and
   link…*. Later saves are picked up automatically.

`test_roundtrip.py` runs steps 2 and 3 headless (with Blender's Python or
the `bpy` wheel), stretching a wall by a metre and adding a slab; then
`modeldesk link house.modeldesk edited.blend out.modeldesk` shows `1 added, 1
updated`, and the wall schedule shows the wall a metre longer.
