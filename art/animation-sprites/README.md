# Animation sprites

These PNG sheets contain the frames used by the board and duel. Keep the transparent padding and each frame's position within its cell when editing the art.

| PNG | Cell | Order |
| --- | --- | --- |
| wizard-actions | 136 × 88 | Classic, Runic, Forest, Ember. Front then back for each. Actions are idle, walk, Fireball, Freeze, Arcane Blade, Poison, Shield, hit, fall. |
| spell-projectiles | 52 × 32 | Fireball, Freeze, Arcane Blade, Poison, Shield, Water Surge, Lightning Bolt, Arcane Spear, then the fused projectile variants. The spear occupies the fused Arcane Blade slot in play. |
| spell-terrain | 144 × 96 | Eight columns per effect. Acid pool, steam, shield, shield seal, ice step, fire, frost, ice, water puddle, charged water, freezing acid, steam screen, reinforced seal. |
| spell-cinematics | 244 × 84 | Ten columns per effect. Fire, frost, acid splash, explosion, steam. |
| duel-bursts | 112 × 96 | Twelve columns per row. Fire, frost, arcane slash, poison, water, lightning and shield. Duel-only bursts, sparks and projectile trails. |
| spell-impact | 112 × 84 | Six columns per effect. For each spell, the rows are charge, hit, miss. Seven normal spell groups are followed by seven fusion groups in the same order. |
| dice-roll | 64 × 64 | Purple roll frames, settled die, then the gold critical frames. The game draws the actual die result over the sprite. |
| arena-decor | 64 × 64 | Eight columns per row. Torch, wake, leaf, spark. |
| arena-backgrounds | 384 × 240 | Base landscape followed by 16 particle overlays per arena. Ruins, snow, river, desert. |

The walking animation uses eight foot placements with pixel boot templates behind the idle robe. Keep the original walk cells in place to preserve the action offsets. Water and lightning use separate sequences of unlit staff poses with their own charge effects. Duel backgrounds use the upper landscape and weather rows from the board atlas.

Run `node scripts/embed-sprites.cjs` after editing a PNG. This embeds the images in the offline HTML and checks Gromi's 2 MiB limit. Increment the manifest version in `src/main.rs` when shipping an updated bundle.
