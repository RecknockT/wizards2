# Wizards 2 for Gromi

A turn-based isometric arena for 2 to 4 players. Each game generates an 11×11 battlefield from one of four templates, with randomized obstacles and three elevation levels. Wizards face the direction they move, and each turn lasts 30 seconds. Choose Free for All with 2–4 players or 2 vs 2 with four players. Team mode pairs the first two seats against the last two and ends when one team remains. Each wizard draws three cards per turn and can play one spell. Inspect the draw and discard piles to plan your next turn, or fuse two matching cards in hand.

- Fireball, Freeze, Poison Bolt, Water Surge, and Lightning Bolt can also target the ground. Fire and acid explode when their areas overlap. Fire and frost neutralize each other where they overlap. Freeze turns overlapping acid into hostile frost. Water creates puddles that apply Wet, and fire turns overlapping puddles into temporary steam that blocks Fireball through those tiles.
- Water Surge applies Wet and extinguishes fire on the target's tile. Lightning Bolt and Freeze consume Wet for extra damage or a larger movement penalty.
- Two Arcane Blade cards become Arcane Spear. Its three extra damage points apply only on a hit. A normal Shield stops one direct or ground spell impact. A Reinforced Shield blocks all impacts until your next turn. Shields leave terrain in place and do not protect against walking through hazards or existing status damage.
- Every successful cast action, including a missed attack, a ground spell or a shield, adds one percentage point to future accuracy. Each uphill level above the target adds five points. A roll one below the displayed target can still hit on an additional accuracy check. Natural 1 always misses and natural 20 always hits.
- Ignite Ground deals 2 damage on cast and 3 on entry, plus 3 burn damage at the start of the victim's next turn. A toxic explosion deals 6 damage before the burn. A fused puddle lasts two rounds instead of one. Teammates are safe from allied ground impacts and can cross allied puddles without becoming Wet. Lightning can still conduct through a puddle.

## Run the bot

You need a Gromi server that supports third-party activities. Download the Windows or Linux x64 binary from [Releases](https://github.com/RecknockT/wizards2/releases/latest). The bot includes the game and its artwork.

On Windows, run `./wizards2-windows-x64.exe ws://127.0.0.1:9000` in PowerShell. On Linux, run `chmod +x wizards2-linux-x64` once, then `./wizards2-linux-x64 ws://127.0.0.1:9000`. When upgrading, stop the previous bot and start the new one from the same working directory to reuse its key.

To build from source, install Git and Rust 1.100 or later and run these commands from this repository.

~~~sh
cargo build --release --locked
cargo run --release --locked -- ws://127.0.0.1:9000
~~~

Use this address when the bot and server run on the same machine. If the bot runs on a different machine, pass the server's full QUIC invite address (`quic://…`) as the argument. You can also set the address with `SERVER_URL`.

On its first run, the bot creates `wizards2.key` and prints the public key used to install the app. Keep this file across restarts and updates to preserve the app's identity. Set `WIZARDS2_KEY_FILE` to use a different path. Keep the private key file private.

## Install in a community

1. Keep the bot running and wait for the `connected to …` message.
2. As a community administrator, open **Integrations → Install an app**.
3. Paste the public key printed by the bot, find **Wizards 2**, and install it.
4. Open **Activities**, start **Wizards 2**, and have another player join the same game.

The bot registers the app manifest and provides the HTML bundle when the server requests it. Keep the bot running to enforce the rules and synchronize games. If the bot restarts during a game, start a new game.

## Development

Run `cargo test --locked` to verify the game rules and message size limits. Run `node scripts/test-activity.cjs` to check the activity bridge, state recovery, targeting and ground duels, and `node scripts/embed-sprites.cjs --check` to verify embedded images. If you change the HTML, increment `VERSION` in `src/main.rs` before deploying so Gromi picks up the new version.

Wizards 2 is based on the Wizards example from [Gromi](https://github.com/ssotomayor/gromi). The project uses the SDK from a pinned revision of that repository.
