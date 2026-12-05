# Animation sprites

These PNG sheets contain the frames used by the board and duel. Keep the transparent padding and each frame's position within its cell when editing the art.

| PNG | Cell | Order |
| --- | --- | --- |
| wizard-actions | 136 × 88 | Classic, Runic, Forest, Ember. Front then back for each. Actions are idle, walk, Fireball, Freeze, Arcane Blade, Poison, Shield, hit, fall. |
| spell-projectiles | 52 × 32 | Fireball, Freeze, Arcane Blade, Poison, Shield, Water Surge, Lightning Bolt, Arcane Spear. |
| spell-terrain | 144 × 96 | Eight columns per effect. Acid pool, steam, shield, shield seal, ice step, fire, frost, ice. |
| spell-cinematics | 244 × 84 | Ten columns per effect. Fire, frost, acid splash, explosion, steam. |
| spell-impact | 112 × 84 | Six columns per effect. For each projectile type, the rows are charge, hit, miss. |
| dice-roll | 64 × 64 | Purple roll frames, settled die, then the gold critical frames. The game draws the actual die result over the sprite. |
| arena-decor | 64 × 64 | Eight columns per row. Torch, wake, leaf, spark. |
| arena-backgrounds | 384 × 240 | Base landscape followed by 16 particle overlays per arena. Ruins, snow, river, desert. |

Run `node scripts/embed-sprites.cjs` after editing a PNG. This embeds the images in the offline HTML and checks Discordia's 2 MiB limit. Increment the manifest version in `src/main.rs` when shipping an updated bundle.
