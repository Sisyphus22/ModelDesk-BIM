# Notice: this is a modified version

ModelDesk BIM is made from [CreaBIM](https://github.com/chopinregis/CreaBIM) 1.2.1, commit `52e5aeb54d7542dfed1068ab40283da23a30341b`. CreaBIM is copyright 2026 Regis Benoit Brice Nde Tene and contributors. Both are free software under the GNU General Public License, version 3 or later ([LICENSE](LICENSE)), with no warranty. ModelDesk BIM is not made or endorsed by the author of CreaBIM: please don't report its problems there unless they happen in CreaBIM too.

## Changed on 30 November 2026

- The program's name, in the app, the guide, the command line, the Blender add-on, exports and packaging.
- The logo, app icon, start-screen picture and the logo on the sheet templates, all drawn anew or supplied by ModelDesk BIM's owner.
- Project files end in `.modeldesk` (templates `.modeldesk-template`, time `.modeldesk-time`). The format is unchanged: CreaBIM's `.creabim` files open and save as they are.
- Settings, logs and templates are kept in folders named ModelDesk BIM, so both programs can be installed side by side. Environment variables start with `MODELDESK_`.
- The installers have their own identity and no longer touch CreaBIM's.
- IFC files name ModelDesk BIM as their author, and files by either program are read as native.
- Added two colour themes, Dusty blue (the one it starts with) and Dusk blue.
- Added eight drawing styles to the 3D view and its renders: Illustration, Ink, Marker, Comic, Blueprint, Balsa model, Pen and wash and Kraft marker (`crates/creabim-render/src/styles.rs`).
- Metric is the standard it starts with, and a project in feet and inches converts to metric in one step (`crates/creabim-core/src/metric.rs`).
- Added thirty-five textured objects to the Catalogue ([objects](objects/README.md)); the Catalogue window no longer copies every object on every frame.
- The starter house is Federal House (`crates/creabim-app/assets/starters/federal-house.json.z`). CreaBIM's own, Ridgeline House, is kept as an earlier one. Any project can be made your own starter house.
- Added textured 3D objects: COLLADA (`.dae`) import with pictures, full shapes in renders, light shapes in drawings (`crates/creabim-exchange/src/dae.rs`, `crates/creabim-geom/src/fullshape.rs`, `crates/creabim-render/src/full.rs`).

## Federal House

The house in the starter project is a real one, in Federal, New South Wales, designed by Edition Office, who made its original plans. Valerija redrew it in CAD as a study, and the model was built from those drawings. The design remains Edition Office's: the licence of this program covers the program, and gives no rights in the design of the house. ModelDesk BIM is not made or endorsed by Edition Office.

## Kept from CreaBIM

- Everything else it does: the modelling, drawing, sheets, schedules, render and file exchange are CreaBIM's own code.
- The names of the Rust crates (`creabim-core` and so on), so CreaBIM's updates can be merged in.
- The names inside files (`CreaBIM_*` property sets, `creabim_id`), so files pass between the two programs.
- CreaBIM's drawing fonts and symbols, under their names and licences (SIL OFL 1.1; see `crates/creabim-app/assets/fonts`).
- `docs/releases` and `docs/evolution`, which are the history of CreaBIM.
