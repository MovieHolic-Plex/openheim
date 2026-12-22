# Openheim art guide

## The world
An archipelago of dead lighthouses. The player is a **keeper**: a weathered human lighthouse keeper in worn oilskins, with a brass storm lantern at the left hip.
The mood is harsh and lived-in: cold wet weather, salt, hard work, and one warm light. Never cute, toy-like or freshly painted.
Woods of coral and gold **umbrella trees**, teal **bellwillows** with hanging strands, basalt terraces, glowing cyan **skyglass**, amber resin, and a walking bell for a boss.
Builders here were lighthouse people: ship's carpentry, pegged joints, rope lashings, brass fittings, round lamp windows, coral roof tiles, warm lamplight against teal dusk.

**Everything is original.** Do not reproduce or lightly alter characters, creatures, props, buildings, logos or signature looks from any other game, film or brand
(so: no Norse/viking motifs, runes, dragon-head gables, longships, horned helmets, blue trolls, pixelated textures). Design from the description above.

## Look
Painterly and grounded: readable silhouette first, then secondary shapes, then small wear. Chamfered edges, slightly uneven parts, nothing perfectly straight or evenly spaced.
Muted base colours with one accent. The shader adds grain, grime and moss, so do not model texture noise. Avoid pure white, pure black and neon.
Palette: aged wood `8c6a4a 6f5138 a07c56`, dark timber `4d382b`, stone `7d7a80 66636b 938f92`, brass `c08a3c`, iron `3e4048`, coral `c2553a e2643f`, teal `2c6470 3f8f8a`,
linen `cdb894`, leather `5b3a2c`, skyglass `4fd0cc`, resin `d98a2c`.

## Files
- `content/models/<prop|item|piece>/<id>.json`: a JSON array of primitives
- `content/bodies/<name>.json`: a skinned character or creature
- colours are decimal numbers of 0xRRGGBB. Units are metres, +Y up, **+Z is the front**, angles in radians (applied Z, then X, then Y).

Generate the JSON with a small Node script when it helps (see `tools/art/` for the ones behind the current models); the JSON is the deliverable.

### Primitives
| op | fields |
| --- | --- |
| `box` | `w h d color`, `taper` (scale of the top), `bevel` (chamfer width; use it on nearly everything) |
| `cyl` | `r0` (bottom) `r1` (top) `h seg color`, `cap` colour, `open`; stands on `at` |
| `lathe` | `profile: [[radius, y], ...]` bottom to top, `seg color` |
| `tube` | `path: [[x,y,z], ...]`, `r: [radius per point]`, `seg color`: branches, rope, handles, horns, arches |
| `rock` | `r color`, `detail` (rings, 5 to 16), `rough` 0..0.3, `cuts` 0..1 (chiselled), `seed` |
| `ball` | `r color rings seg jitter seed` |
| `tri` / `quad` | `a b c (d) color`, counter-clockwise from outside, one-sided |

Shared options: `at`, `rot`, `size` (number or [x,y,z]), `smooth: true` (soft shading; use on lathe, tube, ball), `glow` (0..3 emissive), `sway` (0..1 wind),
`vary` (per-face brightness, default 0.14), `surface`: `plain ground bark rock wood beam masonry metal glass cloth`.

Wood grain: `wood` runs along **Y** on upright faces (posts, wall planks); `beam` runs along **X** everywhere (rails, floorboards, treads).

### Bodies
`bones` (name, parent, at in model space, parents first), `cell` (voxel size: 0.01 person, 0.03 to 0.05 huge), `melt` (how softly blobs of one `layer` merge),
`blobs`: round cones `{bone, layer, a, b, ra, rb, color, material: cloth|leather|brass|paper|skin|hair|eye, flat, cap, rigid, loose, mirror}`,
`trims`: hard parts `{bone, material, mirror, model: [primitives relative to the bone]}`.
Each `layer` is its own closed skin. `mode: "carve"` hollows the layer (eye sockets, mouth line, folds, seams), `mode: "paint"` only recolours it (lips, stubble, stains).
`cell` and `melt` on any blob override them for its whole layer: a face needs about `cell` 0.004 and `melt` 0.012. `mirror` copies a part from a bone ending in `L` to its `R` twin. Bone names are used by animation code: never rename or remove them.

## Seeing your work
From `native/`: `../.playtest/preview.exe --model prop/boulder ../.playtest/art/boulder.png`, then open the PNG. Ids look like `prop/x`, `item/x`, `piece/x`, `body/x`.
It shows front, side, back, three-quarter, close-up and lamplit night, with the keeper beside large things for scale. Look at it, criticise it honestly, and iterate.
Broken JSON is reported with the file name. If another file is broken, someone else is editing it: wait a few seconds and retry.

A script that makes several related models keeps them consistent: `node tools/art/pieces.mjs` rewrites every building piece.

## Budgets (triangles)
Item 200 to 900, small prop 150 to 600, tree 600 to 1500 of wood (leaves are grown automatically from swaying balls and cones), rock 200 to 700,
building piece 150 to 900 (hundreds are drawn at once), furniture 600 to 2500, creature 5k to 20k, boss up to 40k.
