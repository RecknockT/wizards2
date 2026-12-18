use std::time::{Duration, Instant};

use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
use serde_json::{Value, json};

pub const MAX_HP: i32 = 24;
pub const MAX_PLAYERS: usize = 4;
pub const MOVE_POINTS: i32 = 3;
const TURN_LIMIT: Duration = Duration::from_secs(30);
const IGNITE_DAMAGE: i32 = 2;
const BURN_DAMAGE: i32 = 3;
const EXPLOSION_DAMAGE: i32 = 2 * BURN_DAMAGE;
const POISON_DAMAGE: i32 = 2;
const FROST_DAMAGE: i32 = 2;
const GROUND_LIGHTNING_DAMAGE: i32 = 2;
const FUSED_FIREBALL_CRIT_CAP: i32 = 23;
const CONDUCTION_DAMAGE: i32 = 3;
const WET_TURNS: u8 = 2;
const POISON_TURNS: u8 = 2;
const TERRAIN_ROUNDS: u64 = 2;
const SPEAR_BONUS_DAMAGE: i32 = 3;
const HAND_SIZE: usize = 3;
const FUSION_ACCURACY: u8 = 5;

fn spell_damage(base: i32, fused: bool) -> i32 {
    if fused { (base * 6 + 4) / 5 } else { base }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spell {
    Fireball,
    Freeze,
    ArcaneBlade,
    Poison,
    Water,
    Lightning,
}

impl Spell {
    fn name(self) -> &'static str {
        match self {
            Self::Fireball => "fireball",
            Self::Freeze => "freeze",
            Self::ArcaneBlade => "arcane_blade",
            Self::Poison => "poison",
            Self::Water => "water",
            Self::Lightning => "lightning",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "fireball" => Some(Self::Fireball),
            "freeze" => Some(Self::Freeze),
            "arcane_blade" => Some(Self::ArcaneBlade),
            "poison" => Some(Self::Poison),
            "water" => Some(Self::Water),
            "lightning" => Some(Self::Lightning),
            _ => None,
        }
    }

    fn range(self) -> i32 {
        match self {
            Self::Fireball => 4,
            Self::Freeze => 3,
            Self::ArcaneBlade => 1,
            Self::Poison | Self::Water => 3,
            Self::Lightning => 4,
        }
    }

    fn reacts_with(self, other: Self) -> bool {
        matches!((self, other), (Self::Fireball, Self::Poison) | (Self::Poison, Self::Fireball))
    }


    fn neutralizes(self, other: Self) -> bool {
        matches!((self, other), (Self::Fireball, Self::Freeze) | (Self::Freeze, Self::Fireball))
    }


    fn base_chance(self) -> u8 {
        match self {
            Self::Fireball => 50,
            Self::Freeze => 60,
            Self::ArcaneBlade => 80,
            Self::Poison => 65,
            Self::Water => 70,
            Self::Lightning => 55,
        }
    }

    fn hit_chance(self, accuracy_bonus: u8, height_bonus: u8) -> u8 {
        (self.base_chance() + accuracy_bonus + height_bonus).min(95)
    }

    fn roll(self, rng: &mut impl Rng, chance: u8) -> (&'static str, u8, i32, Option<u8>) {
        let (name, damage) = match self {
            Self::Fireball => ("fireball", 8..=11),
            Self::Freeze => ("freeze", 5..=7),
            Self::ArcaneBlade => ("arcane_blade", 6..=8),
            Self::Poison => ("poison", 3..=5),
            Self::Water => ("water", 4..=6),
            Self::Lightning => ("lightning", 5..=8),
        };
        let die = rng.gen_range(1..=20);
        let cutoff = 20 - chance / 5;
        // Resolve the boundary face separately to preserve one-point accuracy bonuses.
        let edge_roll = (die == cutoff && die > 1 && !chance.is_multiple_of(5))
            .then(|| rng.gen_range(1..=5));
        let damage = match die {
            20 => rng.gen_range(damage) * 2,
            1 => 0,
            _ if die > cutoff => rng.gen_range(damage),
            _ if edge_roll.is_some_and(|roll| roll <= chance % 5) => rng.gen_range(damage),
            _ => 0,
        };
        (name, die, damage, edge_roll)
    }
}
pub const MAP_SIZE: usize = 11;
type TilePosition = (i32, i32);
type Terrace = (usize, usize, usize, usize, u8);
const LOG_LINES: usize = 12;

// Corners are the spawns, so the map must leave them walkable every time.
const SPAWNS: [(i32, i32); 4] = [
    (2, 2),
    (8, 8),
    (8, 2),
    (2, 8),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tile {
    Grass,
    Path,
    Bridge,
    Water,
    Ice,
    Tree,
    Wall,
}

#[derive(Clone, Debug)]
pub struct Map {
    pub width: usize,
    pub height: usize,
    pub grid: Vec<Vec<Tile>>,
    elevations: Vec<Vec<u8>>,
    name: &'static str,
}

impl Map {
    pub fn new(width: usize, height: usize) -> Self {
        Map {
            width,
            height,
            grid: vec![vec![Tile::Grass; width]; height],
            elevations: vec![vec![0; width]; height],
            name: "",
        }
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.width as i32 && y < self.height as i32
    }

    pub fn tile_at(&self, x: i32, y: i32) -> Option<Tile> {
        if !self.in_bounds(x, y) {
            return None;
        }
        Some(self.grid[y as usize][x as usize])
    }

    pub fn walkable(&self, x: i32, y: i32) -> bool {
        match self.tile_at(x, y) {
            Some(Tile::Wall) | Some(Tile::Water) | Some(Tile::Tree) | None => false,
            Some(_) => true,
        }
    }

    fn can_step(&self, from: (i32, i32), to: (i32, i32)) -> bool {
        self.walkable(to.0, to.1)
            && self.elevations[from.1 as usize][from.0 as usize]
                .abs_diff(self.elevations[to.1 as usize][to.0 as usize]) <= 1
    }

    pub fn neighbors(&self, x: i32, y: i32) -> impl Iterator<Item = (i32, i32)> {
        [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)].into_iter()
    }

    pub fn reachable(
        &self,
        start_x: i32,
        start_y: i32,
        max_cost: i32,
        is_blocked: &dyn Fn(i32, i32) -> bool,
        step_cost: &dyn Fn(i32, i32) -> i32,
    ) -> std::collections::HashMap<(i32, i32), i32> {
        let mut cost: std::collections::HashMap<(i32, i32), i32> = std::collections::HashMap::new();
        cost.insert((start_x, start_y), 0);
        let mut frontier: Vec<(i32, i32)> = vec![(start_x, start_y)];
        while let Some((x, y)) = frontier.pop() {
            let c = cost[&(x, y)];
            if c >= max_cost {
                continue;
            }
            for (nx, ny) in self.neighbors(x, y) {
                if !self.can_step((x, y), (nx, ny)) || is_blocked(nx, ny) {
                    continue;
                }
                let next_cost = c + step_cost(nx, ny);
                if next_cost > max_cost || cost.get(&(nx, ny)).is_some_and(|&existing| existing <= next_cost) {
                    continue;
                }
                cost.insert((nx, ny), next_cost);
                frontier.push((nx, ny));
            }
        }
        cost.remove(&(start_x, start_y));
        cost
    }

    pub fn generate(rng: &mut impl Rng) -> Self {
        Self::from_seed(rng.next_u64())
    }

    fn from_seed(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut map = Self::arena(rng.gen_range(0..4));
        for _ in 0..rng.gen_range(0..4) {
            let old = map.clone();
            for y in 0..MAP_SIZE {
                for x in 0..MAP_SIZE {
                    map.grid[y][x] = old.grid[MAP_SIZE - 1 - x][y];
                    map.elevations[y][x] = old.elevations[MAP_SIZE - 1 - x][y];
                }
            }
        }

        // Keep the template's crossings and give opposite sides the same changes.
        for _ in 0..12 {
            let x = rng.gen_range(1..MAP_SIZE - 1);
            let y = rng.gen_range(1..MAP_SIZE - 1);
            let opposite = (MAP_SIZE - 1 - x, MAP_SIZE - 1 - y);
            let pair = [(x, y), opposite];
            if pair.iter().any(|&(x, y)| {
                SPAWNS.contains(&(x as i32, y as i32))
                    || (x, y) == (MAP_SIZE / 2, MAP_SIZE / 2)
                    || map.grid[y][x] != Tile::Grass
            }) {
                continue;
            }
            let (tile, elevation) = match rng.gen_range(0..5) {
                0 => (Tile::Tree, None),
                1 => (Tile::Water, Some(0)),
                2 => (Tile::Wall, None),
                3 => (Tile::Grass, Some(1)),
                _ => (Tile::Grass, Some(0)),
            };
            let mut candidate = map.clone();
            for (x, y) in pair {
                candidate.grid[y][x] = tile;
                if let Some(level) = elevation {
                    candidate.elevations[y][x] = level;
                }
            }
            if candidate.all_walkable_tiles_connected() {
                map = candidate;
            }
        }
        map
    }

    fn all_walkable_tiles_connected(&self) -> bool {
        let (x, y) = SPAWNS[0];
        let reachable = self.reachable(x, y, (self.width * self.height) as i32, &|_, _| false, &|_, _| 1);
        (0..self.height as i32).all(|y1| {
            (0..self.width as i32).all(|x1| {
                (x1, y1) == (x, y) || !self.walkable(x1, y1) || reachable.contains_key(&(x1, y1))
            })
        })
    }

    fn arena(index: usize) -> Self {
        let (name, rows) = [
            ("Broken Cloister", [
                "###########",
                "#ggggggggg#",
                "#gppgggppg#",
                "#gpg#g#gpg#",
                "#ggg#g#ggg#",
                "#ppppppppp#",
                "#ggg#g#ggg#",
                "#gpg#g#gpg#",
                "#gppgggppg#",
                "#ggggggggg#",
                "###########",
            ]),
            ("Twin Pools", [
                "###########",
                "#ggggggggg#",
                "#gppgtgppg#",
                "#gpgwgwgpg#",
                "#gggwgwggg#",
                "#ppppppppp#",
                "#gggwgwggg#",
                "#gpgwgwgpg#",
                "#gppgtgppg#",
                "#ggggggggg#",
                "###########",
            ]),
            ("River Crossing", [
                "###########",
                "#ggggwgggg#",
                "#ggtgbgtgg#",
                "#gggtwgggg#",
                "#gtggwggtg#",
                "#ggggbgggg#",
                "#ggggwgggg#",
                "#tgggwggwt#",
                "#ggtgbgtgg#",
                "#ggggwgggg#",
                "###########",
            ]),
            ("Twin Citadels", [
                "###########",
                "#ggggggggg#",
                "#gg#ggg#gg#",
                "#gg#ggg#gg#",
                "#ggpgggpgg#",
                "#gg#ggg#gg#",
                "#ggpgggpgg#",
                "#gg#ggg#gg#",
                "#gg#ggg#gg#",
                "#ggggggggg#",
                "###########",
            ]),
        ][index];
        let mut map = Self::new(MAP_SIZE, MAP_SIZE);
        map.name = name;
        for (y, row) in rows.iter().enumerate() {
            for (x, tile) in row.bytes().enumerate() {
                map.grid[y][x] = match tile {
                    b'#' => Tile::Wall,
                    b'w' => Tile::Water,
                    b't' => Tile::Tree,
                    b'p' => Tile::Path,
                    b'b' => Tile::Bridge,
                    _ => Tile::Grass,
                };
            }
        }
        let terraces: [&[Terrace]; 4] = [
            &[(2, 7, 4, 9, 1), (2, 8, 3, 9, 2), (6, 1, 8, 3, 1), (7, 1, 8, 2, 2)],
            &[(2, 2, 3, 4, 1), (2, 3, 2, 4, 2), (7, 6, 8, 8, 1), (8, 6, 8, 7, 2)],
            &[(1, 3, 3, 6, 1), (1, 4, 2, 5, 2), (7, 4, 9, 7, 1), (8, 5, 9, 6, 2)],
            &[(1, 2, 3, 8, 1), (2, 3, 3, 7, 2), (7, 2, 9, 8, 1), (7, 3, 8, 7, 2)],
        ];
        for &(left, top, right, bottom, level) in terraces[index] {
            for y in top..=bottom {
                for x in left..=right {
                    if map.grid[y][x] != Tile::Water {
                        map.elevations[y][x] = level;
                    }
                }
            }
        }
        map
    }

    fn clear_shot(&self, from: (i32, i32), to: (i32, i32), obscured: impl Fn(i32, i32) -> bool) -> bool {
        let (mut x, mut y) = from;
        let dx = (to.0 - x).abs();
        let dy = (to.1 - y).abs();
        let sx = (to.0 - x).signum();
        let sy = (to.1 - y).signum();
        let blocks = |x, y| matches!(self.tile_at(x, y), Some(Tile::Tree | Tile::Wall))
            || ((x, y) != from && (x, y) != to && obscured(x, y));
        let (mut ix, mut iy) = (0, 0);
        while (x, y) != to {
            let horizontal = (2 * ix + 1) * dy;
            let vertical = (2 * iy + 1) * dx;
            if horizontal == vertical && (blocks(x + sx, y) || blocks(x, y + sy)) {
                return false;
            }
            if horizontal <= vertical {
                x += sx;
                ix += 1;
            }
            if vertical <= horizontal {
                y += sy;
                iy += 1;
            }
            if (x, y) != to && blocks(x, y) {
                return false;
            }
        }
        true
    }

    pub fn to_json(&self) -> Vec<String> {
        self.grid
            .iter()
            .map(|row| {
                row.iter()
                    .map(|t| match t {
                        Tile::Grass => 'g',
                        Tile::Path => 'p',
                        Tile::Bridge => 'b',
                        Tile::Water => 'w',
                        Tile::Ice => 'i',
                        Tile::Tree => 't',
                        Tile::Wall => '#',
                    })
                    .collect()
            })
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Lobby,
    Playing,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Card {
    Spell(Spell),
    Shield,
}

impl Card {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        if name == "shield" { Some(Self::Shield) } else { Spell::parse(name).map(Self::Spell) }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Spell(spell) => spell.name(),
            Self::Shield => "shield",
        }
    }
}

#[derive(Clone, Debug)]
struct SpellDeck {
    draw: Vec<Card>,
    hand: Vec<Card>,
    discard: Vec<(Card, bool)>,
    fused: Option<Card>,
    rng: StdRng,
}

impl SpellDeck {
    fn new(mut rng: StdRng) -> Self {
        let mut draw = [
            Card::Spell(Spell::Fireball), Card::Spell(Spell::Freeze),
            Card::Spell(Spell::Poison), Card::Spell(Spell::ArcaneBlade),
            Card::Spell(Spell::Water), Card::Spell(Spell::Lightning), Card::Shield,
        ].repeat(2);
        draw.shuffle(&mut rng);
        Self { draw, hand: Vec::new(), discard: Vec::new(), fused: None, rng }
    }

    fn draw_hand(&mut self) {
        for _ in 0..HAND_SIZE {
            if self.draw.is_empty() {
                self.draw.extend(self.discard.drain(..).map(|(card, _)| card));
                self.draw.shuffle(&mut self.rng);
            }
            if let Some(card) = self.draw.pop() {
                self.hand.push(card);
            }
        }
    }

    fn play(&mut self, card: Card) -> Result<(), String> {
        let index = self.hand.iter().position(|&held| held == card)
            .ok_or("that spell card isn't in your hand")?;
        self.discard.push((self.hand.remove(index), true));
        Ok(())
    }

    fn fuse(&mut self, card: Card) -> Result<(), String> {
        if self.fused.is_some() {
            return Err("you already fused a card this turn".into());
        }
        let copies = self.hand.iter().filter(|&&held| held == card).count();
        if copies < 2 {
            return Err("fusion needs two copies of the same spell".into());
        }
        self.fused = Some(card);
        Ok(())
    }

    fn play_card(&mut self, card: Card) -> Result<bool, String> {
        self.play(card)?;
        let fused = self.fused == Some(card);
        if fused {
            self.play(card)?;
            self.fused = None;
        }
        Ok(fused)
    }

    fn discard_hand(&mut self) {
        self.discard.extend(self.hand.drain(..).map(|card| (card, false)));
        self.fused = None;
    }

}

#[derive(Clone, Debug)]
pub struct Wizard {
    team: Option<u8>,
    pub key: String,
    pub hp: i32,
    pub initiative: u8,
    pub x: i32,
    pub y: i32,
    pub accuracy_bonus: u8,
    chill_penalty: i32,
    wet_turns: u8,
    poison_turns: u8,
    burning: bool,
    shielded: bool,
    reinforced_shield: bool,
    deck: SpellDeck,
}

impl Wizard {
    fn gain_accuracy(&mut self) {
        self.accuracy_bonus = (self.accuracy_bonus + 1).min(100);
    }

    fn block_spell(&mut self) -> bool {
        self.reinforced_shield || std::mem::take(&mut self.shielded)
    }
}

/// One instance of the game. Every roll happens here, on the bot: a page that
/// rolled for itself could pick its own numbers.
#[derive(Debug)]
struct TerrainEffect {
    cast_id: u64,
    owner: usize,
    x: i32,
    y: i32,
    spell: Spell,
    fused: bool,
    expires: u64,
}

#[derive(Debug)]
pub struct Game {
    pub phase: Phase,
    pub map: Map,
    /// In turn order, highest initiative first.
    pub wizards: Vec<Wizard>,
    turn: usize,
    turn_deadline: Instant,
    turn_serial: u64,
    terrain: Vec<TerrainEffect>,
    steam: std::collections::HashMap<(i32, i32), u64>,
    move_points: i32,
    attack_used: bool,
    log: Vec<Value>,
    last: Option<Value>,
    winner: Option<String>,
    /// Bumped on every change, so a page animates each action exactly once.
    seq: u64,
}

impl Default for Game {
    fn default() -> Self {
        Game {
            phase: Phase::Lobby,
            map: Map::new(MAP_SIZE, MAP_SIZE),
            wizards: Vec::new(),
            turn: 0,
            turn_deadline: Instant::now(),
            turn_serial: 0,
            terrain: Vec::new(),
            steam: Default::default(),
            move_points: MOVE_POINTS,
            attack_used: false,
            log: Vec::new(),
            last: None,
            winner: None,
            seq: 0,
        }
    }
}

impl Game {
    pub fn current(&self) -> Option<&str> {
        (self.phase == Phase::Playing).then(|| self.wizards[self.turn].key.as_str())
    }

    pub fn start(&mut self, players: &[String], rng: &mut impl Rng) -> Result<(), String> {
        self.start_mode(players, false, rng)
    }

    pub fn start_mode(&mut self, players: &[String], teams: bool, rng: &mut impl Rng) -> Result<(), String> {
        if self.phase == Phase::Playing {
            return Err("a game is already on".into());
        }
        if !(2..=MAX_PLAYERS).contains(&players.len()) {
            return Err(format!("a game needs 2 to {MAX_PLAYERS} players"));
        }
        if teams && players.len() != 4 { return Err("2v2 requires four players".into()); }
        self.map = Map::generate(rng);
        self.turn_serial = 0;
        self.terrain.clear();
        self.steam.clear();
        self.log.clear();
        self.note(json!({ "k": "start", "count": players.len() }));
        let rolls = self.roll_initiative(players, rng);
        let mut spawns = SPAWNS;
        // The only corner between both opponents must not always go last.
        if players.len() == 3 {
            spawns.shuffle(rng);
        }
        self.wizards = rolls
            .into_iter()
            .enumerate()
            .map(|(i, (key, initiative))| {
                let seat = players.iter().position(|player| *player == key).unwrap();
                let team = teams.then_some((seat / 2 + 1) as u8);
                let spawn = if teams { [0, 2, 3, 1][seat] } else { i };
                Wizard {
                    team,
                    key,
                    hp: MAX_HP,
                    initiative,
                    x: spawns[spawn].0,
                    y: spawns[spawn].1,
                    accuracy_bonus: 0,
                    chill_penalty: 0,
                    wet_turns: 0,
                    poison_turns: 0,
                    burning: false,
                    shielded: false,
                    reinforced_shield: false,
                    deck: SpellDeck::new(StdRng::from_rng(&mut *rng).expect("game RNG seeds the deck")),
                }
            })
            .collect();
        self.turn = 0;
        self.wizards[0].deck.draw_hand();
        self.turn_deadline = Instant::now() + TURN_LIMIT;
        self.move_points = MOVE_POINTS;
        self.attack_used = false;
        self.last = None;
        self.winner = None;
        self.phase = Phase::Playing;
        self.seq += 1;
        Ok(())
    }

    /// Everybody rolls a d20; anyone sharing a number with someone else rolls
    /// again, until every number is different.
    fn roll_initiative(&mut self, players: &[String], rng: &mut impl Rng) -> Vec<(String, u8)> {
        let mut rolls: Vec<(String, u8)> = players
            .iter()
            .map(|k| (k.clone(), rng.gen_range(1..=20)))
            .collect();
        for (k, r) in &rolls {
            self.note(json!({ "k": "init", "who": k, "roll": r }));
        }
        loop {
            let tied: Vec<usize> = (0..rolls.len())
                .filter(|&i| rolls.iter().filter(|(_, r)| *r == rolls[i].1).count() > 1)
                .collect();
            if tied.is_empty() {
                break;
            }
            let who: Vec<&String> = tied.iter().map(|&i| &rolls[i].0).collect();
            self.note(json!({ "k": "tie", "who": who }));
            for i in tied {
                rolls[i].1 = rng.gen_range(1..=20);
                self.note(json!({ "k": "init", "who": rolls[i].0, "roll": rolls[i].1 }));
            }
        }
        rolls.sort_by_key(|r| std::cmp::Reverse(r.1));
        rolls
    }

    /// Reachable tiles for the player whose turn it is, with the path cost.
    pub fn reachable(&self) -> std::collections::HashMap<(i32, i32), i32> {
        if self.phase != Phase::Playing {
            return std::collections::HashMap::new();
        }
        let wiz = &self.wizards[self.turn];
        let blocked: std::collections::HashSet<(i32, i32)> = self.wizards
            .iter()
            .filter(|w| w.hp > 0 && w.key != wiz.key)
            .map(|w| (w.x, w.y))
            .collect();
        self.map.reachable(wiz.x, wiz.y, self.move_points, &|x, y| blocked.contains(&(x, y)),
            &|x, y| self.movement_cost(self.turn, x, y))
    }

    fn allied(a: Option<u8>, b: Option<u8>) -> bool {
        a.is_some() && a == b
    }

    fn hostile_frost(&self, wizard: usize, x: i32, y: i32) -> bool {
        self.map.tile_at(x, y) != Some(Tile::Ice) && self.terrain.iter().any(|effect| {
            effect.spell == Spell::Freeze && effect.owner != wizard && (effect.x, effect.y) == (x, y)
                && !Self::allied(self.wizards[wizard].team, self.wizards[effect.owner].team)
        })
    }

    fn movement_cost(&self, wizard: usize, x: i32, y: i32) -> i32 {
        if self.hostile_frost(wizard, x, y) { 2 } else { 1 }
    }


    fn spell_obstacle(&self, caster: &Wizard, (x, y): (i32, i32), spell: Spell) -> Option<&'static str> {
        let distance = (x - caster.x).abs() + (y - caster.y).abs();
        if distance > spell.range() {
            return Some("out of range");
        }
        if spell == Spell::Fireball {
            let from = (caster.x, caster.y);
            if !self.map.clear_shot(from, (x, y), |_, _| false) {
                return Some("blocked by cover");
            }
            if !self.map.clear_shot(from, (x, y), |sx, sy| self.steam.contains_key(&(sx, sy))) {
                return Some("blocked by steam");
            }
        }
        None
    }

    fn height_bonus(&self, caster: &Wizard, target: &Wizard) -> u8 {
        let level = |wizard: &Wizard| {
            self.map.elevations.get(wizard.y as usize)
                .and_then(|row| row.get(wizard.x as usize))
                .copied().unwrap_or_default()
        };
        level(caster).saturating_sub(level(target)) * 5
    }

    fn targets(&self) -> Vec<Value> {
        if self.phase != Phase::Playing || self.attack_used {
            return Vec::new();
        }
        let caster = &self.wizards[self.turn];
        self.wizards.iter()
            .filter(|w| w.hp > 0 && w.key != caster.key && !Self::allied(w.team, caster.team))
            .map(|w| json!({
                "key": w.key,
                "height_bonus": self.height_bonus(caster, w),
                "fireball": self.spell_obstacle(caster, (w.x, w.y), Spell::Fireball),
                "freeze": self.spell_obstacle(caster, (w.x, w.y), Spell::Freeze),
                "arcane_blade": self.spell_obstacle(caster, (w.x, w.y), Spell::ArcaneBlade),
                "poison": self.spell_obstacle(caster, (w.x, w.y), Spell::Poison),
                "water": self.spell_obstacle(caster, (w.x, w.y), Spell::Water),
                "lightning": self.spell_obstacle(caster, (w.x, w.y), Spell::Lightning),
                "conductive": self.conductive((w.x, w.y)),
                "wet": w.wet_turns > 0,
            }))
            .collect()
    }

    fn move_targets(&self, reachable: &std::collections::HashMap<(i32, i32), i32>) -> Vec<Value> {
        if self.phase != Phase::Playing || self.attack_used {
            return Vec::new();
        }
        let mut caster = self.wizards[self.turn].clone();
        let spells = [Spell::Fireball, Spell::Freeze, Spell::ArcaneBlade, Spell::Poison, Spell::Water, Spell::Lightning];
        reachable.keys().map(|&(x, y)| {
            (caster.x, caster.y) = (x, y);
            let targets: Vec<_> = self.wizards.iter().enumerate()
                .filter(|(_, foe)| foe.hp > 0 && foe.key != caster.key && !Self::allied(foe.team, caster.team))
                .filter_map(|(i, foe)| {
                    let bonus = self.height_bonus(&caster, foe);
                    let rolls = spells.map(|spell| {
                        self.spell_obstacle(&caster, (foe.x, foe.y), spell).is_none()
                            .then(|| 21 - spell.hit_chance(caster.accuracy_bonus, bonus) / 5)
                    });
                    rolls.iter().any(Option::is_some).then(|| json!([i, rolls]))
                }).collect();
            json!([x, y, targets])
        }).collect()
    }


    fn terrain_supports(&self, x: i32, y: i32, spell: Spell) -> bool {
        match self.map.tile_at(x, y) {
            Some(Tile::Grass | Tile::Path | Tile::Bridge) => spell != Spell::ArcaneBlade,
            Some(Tile::Ice | Tile::Water) if spell == Spell::Lightning => true,
            Some(Tile::Water) => spell == Spell::Freeze,
            Some(Tile::Ice) => spell == Spell::Fireball && self.terrain.iter().any(|e|
                e.spell == Spell::Freeze && (e.x, e.y) == (x, y) && e.expires > self.turn_serial),
            _ => false,
        }
    }

    fn makes_steam(spell: Spell, existing: Spell) -> bool {
        matches!((spell, existing), (Spell::Water, Spell::Fireball) | (Spell::Fireball, Spell::Water))
    }

    fn terrain_conflict(&self, x: i32, y: i32, spell: Spell) -> bool {
        spell != Spell::Lightning && self.terrain.iter().any(|effect| {
            (effect.x, effect.y) == (x, y)
                && !spell.reacts_with(effect.spell)
                && !spell.neutralizes(effect.spell)
                && !Self::makes_steam(spell, effect.spell)
                && (spell, effect.spell) != (Spell::Freeze, Spell::Poison)
        })
    }

    fn steam_tiles(&self, spell: Spell, tiles: &[(i32, i32)]) -> Vec<(i32, i32)> {
        self.terrain.iter().filter(|effect| Self::makes_steam(spell, effect.spell)
            && tiles.contains(&(effect.x, effect.y))).map(|effect| (effect.x, effect.y)).collect()
    }

    fn terrain_footprint(&self, x: i32, y: i32, spell: Spell) -> Vec<(i32, i32)> {
        let caster = &self.wizards[self.turn];
        let mut tiles = vec![(x, y)];
        if spell == Spell::Lightning {
            tiles.extend([(-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter()
                .map(|(dx, dy)| (x + dx, y + dy))
                .filter(|&(nx, ny)| (nx, ny) != (caster.x, caster.y) && self.terrain_supports(nx, ny, spell)));
            return tiles;
        }
        tiles.extend(self.map.neighbors(x, y).filter(|&(nx, ny)| {
            self.terrain_supports(nx, ny, spell)
                && !self.terrain_conflict(nx, ny, spell)
                && (spell == Spell::Freeze || (caster.x, caster.y) != (nx, ny))
        }));
        tiles
    }


    fn terrain_area(&self, x: i32, y: i32, spell: Spell) -> (Vec<TilePosition>, bool, Vec<TilePosition>) {
        let mut tiles = self.terrain_footprint(x, y, spell);
        let neutralized = self.terrain.iter()
            .filter(|effect| spell.neutralizes(effect.spell) && tiles.contains(&(effect.x, effect.y)))
            .map(|effect| (effect.x, effect.y)).collect();
        let reactions: std::collections::HashSet<_> = self.terrain.iter()
            .filter(|effect| spell.reacts_with(effect.spell) && tiles.contains(&(effect.x, effect.y)))
            .map(|effect| effect.cast_id)
            .collect();
        if reactions.is_empty() { return (tiles, false, neutralized); }
        for effect in &self.terrain {
            let tile = (effect.x, effect.y);
            if reactions.contains(&effect.cast_id) && !tiles.contains(&tile) {
                tiles.push(tile);
            }
        }
        (tiles, true, neutralized)
    }


    fn terrain_obstacle(&self, x: i32, y: i32, spell: Spell) -> Option<&'static str> {
        if !self.terrain_supports(x, y, spell) { return Some("that spell cannot affect this tile"); }
        if self.terrain_conflict(x, y, spell) {
            return Some("that tile is already affected");
        }
        let caster = &self.wizards[self.turn];
        if self.wizards.iter().any(|w| w.hp > 0 && (w.x, w.y) == (x, y)
            && w.key == caster.key)
        {
            return Some("that tile is occupied");
        }
        self.spell_obstacle(&self.wizards[self.turn], (x, y), spell)
    }

    fn touch_hazard(wizard: &mut Wizard, spell: Spell, fused: bool) -> i32 {
        let base = match spell {
            Spell::Fireball => {
                wizard.burning = true;
                BURN_DAMAGE
            }
            Spell::Poison => {
                wizard.poison_turns = wizard.poison_turns.max(1);
                POISON_DAMAGE
            }
            _ => return 0,
        };
        let damage = spell_damage(base, fused).min(wizard.hp);
        wizard.hp -= damage;
        damage
    }


    pub(crate) fn fuse_cards(&mut self, by: &str, card: Card) -> Result<(), String> {
        if self.current() != Some(by) { return Err("it isn't your turn".into()); }
        if self.attack_used { return Err("already cast a spell this turn".into()); }
        self.wizards[self.turn].deck.fuse(card)?;
        self.last = None;
        self.seq += 1;
        Ok(())
    }

    pub fn cast_terrain(&mut self, by: &str, x: i32, y: i32, spell: Spell) -> Result<(), String> {
        if self.current() != Some(by) { return Err("it isn't your turn".into()); }
        if self.attack_used { return Err("already cast a spell this turn".into()); }
        if let Some(reason) = self.terrain_obstacle(x, y, spell) { return Err(reason.into()); }

        let name = match spell {
            Spell::Freeze => "freeze",
            Spell::Fireball => "fireball",
            Spell::Poison => "poison",
            Spell::Lightning => "lightning",
            Spell::Water => "water",
            _ => return Err("that spell only targets wizards".into()),
        };
        let fused = self.wizards[self.turn].deck.play_card(Card::Spell(spell))?;
        self.wizards[self.turn].gain_accuracy();
        let (tiles, explosion, neutralized) = self.terrain_area(x, y, spell);
        let steamed = self.steam_tiles(spell, &tiles);
        let solidified: Vec<_> = self.terrain.iter().filter(|effect| spell == Spell::Freeze
            && effect.spell == Spell::Poison && tiles.contains(&(effect.x, effect.y)))
            .map(|effect| (effect.x, effect.y)).collect();
        let steam_expires = self.turn_serial + self.wizards.len() as u64;
        self.steam.extend(steamed.iter().map(|&tile| (tile, steam_expires)));
        let conductive_tiles: Vec<_> = tiles.iter().copied()
            .filter(|&tile| spell == Spell::Lightning && self.conductive(tile)).collect();
        if spell == Spell::Freeze {
            for &(tx, ty) in &tiles {
                if self.map.tile_at(tx, ty) == Some(Tile::Water) {
                    self.map.grid[ty as usize][tx as usize] = Tile::Ice;
                }
            }
        }
        self.attack_used = true;
        self.seq += 1;
        if spell != Spell::Lightning {
            let residue = if explosion { Spell::Fireball } else { spell };
            let rounds = if explosion || (spell == Spell::Water && !fused) { 1 } else { TERRAIN_ROUNDS };
            let expires = self.turn_serial + rounds * self.wizards.len() as u64;
            let cast_id = self.seq;
            self.terrain.retain_mut(|effect| {
                let tile = (effect.x, effect.y);
                if neutralized.contains(&tile) && self.map.tile_at(effect.x, effect.y) == Some(Tile::Ice) {
                    effect.expires = self.turn_serial;
                    return true;
                }
                !tiles.contains(&tile)
            });
            self.terrain.extend(tiles.iter().filter(|tile| !neutralized.contains(tile) && !steamed.contains(tile))
                .map(|&(x, y)| TerrainEffect { cast_id, owner: self.turn, x, y, spell: residue, fused, expires }));
        }
        let mut affected = Vec::new();
        let mut fallen = Vec::new();
        let caster_team = self.wizards[self.turn].team;
        for (i, wizard) in self.wizards.iter_mut().enumerate() {
            let tile = (wizard.x, wizard.y);
            if wizard.hp <= 0 || !tiles.contains(&tile) || steamed.contains(&tile)
                || (i != self.turn && Self::allied(wizard.team, caster_team)) { continue; }
            if spell == Spell::Freeze && (i == self.turn || self.map.tile_at(wizard.x, wizard.y) == Some(Tile::Ice)) {
                continue;
            }
            let hp_before = wizard.hp;
            let canceled = neutralized.contains(&(wizard.x, wizard.y));
            let blocked = wizard.block_spell();
            let wet_combo = spell == Spell::Lightning && !blocked && wizard.wet_turns > 0;
            let conducts = spell == Spell::Lightning && !blocked
                && (wet_combo || conductive_tiles.contains(&tile));
            let soaked = spell == Spell::Water && !blocked;
            if soaked { wizard.wet_turns = WET_TURNS; }
            let damage = if blocked {
                0
            } else if spell == Spell::Lightning {
                if wet_combo { wizard.wet_turns = 0; }
                let damage = spell_damage(GROUND_LIGHTNING_DAMAGE + if conducts { CONDUCTION_DAMAGE } else { 0 }, fused).min(wizard.hp);
                wizard.hp -= damage;
                damage
            } else if explosion && !canceled {
                let damage = spell_damage(EXPLOSION_DAMAGE, fused).min(wizard.hp);
                wizard.hp -= damage;
                wizard.burning = true;
                damage
            } else if spell == Spell::Freeze {
                let damage = spell_damage(FROST_DAMAGE, fused).min(wizard.hp);
                wizard.hp -= damage;
                damage
            } else if spell == Spell::Fireball {
                if !canceled { wizard.burning = true; }
                let damage = spell_damage(IGNITE_DAMAGE, fused).min(wizard.hp);
                wizard.hp -= damage;
                damage
            } else {
                Self::touch_hazard(wizard, spell, fused)
            };
            if damage == 0 && !blocked && !soaked { continue; }
            let down = wizard.hp == 0;
            affected.push(json!({
                "who": wizard.key, "x": wizard.x, "y": wizard.y, "hp_before": hp_before,
                "damage": damage, "poisoned": !blocked && !explosion && spell == Spell::Poison, "down": down,
                "blocked": blocked, "conducts": conducts, "wet_combo": wet_combo, "soaked": soaked,
            }));
            if down { fallen.push(wizard.key.clone()); }
        }
        self.expire_terrain();
        let action = json!({
            "k": "terrain", "seq": self.seq, "by": by, "spell": name, "fused": fused, "x": x, "y": y, "tiles": tiles, "affected": affected, "explosion": explosion, "neutralized": neutralized, "steamed": steamed, "solidified": solidified, "conductive_tiles": conductive_tiles,
        });
        self.note(action.clone());
        if !fallen.is_empty() {
            let caster_down = self.wizards[self.turn].hp == 0;
            for who in fallen { self.note(json!({ "k": "down", "who": who })); }
            if !self.check_over() && caster_down { self.advance_turn(); }
        }
        self.last = Some(action);
        Ok(())
    }

    fn expire_terrain(&mut self) {
        self.steam.retain(|_, expires| *expires > self.turn_serial);
        self.terrain.retain(|effect| {
            if effect.expires > self.turn_serial { return true; }
            if effect.spell != Spell::Freeze || self.map.grid[effect.y as usize][effect.x as usize] != Tile::Ice { return false; }
            if self.wizards.iter().any(|w| w.hp > 0 && (w.x, w.y) == (effect.x, effect.y)) {
                return true;
            }
            self.map.grid[effect.y as usize][effect.x as usize] = Tile::Water;
            false
        });
    }

    pub fn step(&mut self, by: &str, x: i32, y: i32) -> Result<(), String> {
        if self.current() != Some(by) {
            return Err("it isn't your turn".into());
        }
        let i = self.wizards.iter().position(|w| w.key == by).unwrap();
        let reachable = self.reachable();
        let Some(&cost) = reachable.get(&(x, y)) else {
            return Err("can't reach that tile".into());
        };
        let start = (self.wizards[i].x, self.wizards[i].y);
        let mut tile = (x, y);
        let mut path = vec![tile];
        let mut remaining = cost;
        while remaining > 0 {
            remaining -= self.movement_cost(i, tile.0, tile.1);
            if remaining == 0 { break; }
            tile = self.map.neighbors(tile.0, tile.1)
                .find(|&neighbor| self.map.can_step(neighbor, tile) && reachable.get(&neighbor) == Some(&remaining))
                .expect("every reachable tile has a predecessor");
            path.push(tile);
        }
        path.push(start);
        path.reverse();
        let mut burns = Vec::new();
        let mut poisoned = false;
        let mut soaked = false;
        let mut steps = 0;
        let mut spent = 0;
        for &(x, y) in path.iter().skip(1) {
            self.wizards[i].x = x;
            self.wizards[i].y = y;
            steps += 1;
            let step_cost = self.movement_cost(i, x, y);
            spent += step_cost;
            if let Some((spell, fused)) = self.terrain.iter().find(|effect| (effect.x, effect.y) == (x, y))
                .filter(|effect| effect.owner == i
                    || !Self::allied(self.wizards[i].team, self.wizards[effect.owner].team))
                .map(|effect| (effect.spell, effect.fused))
            {
                if spell == Spell::Water {
                    self.wizards[i].wet_turns = WET_TURNS;
                    soaked = true;
                }
                let damage = Self::touch_hazard(&mut self.wizards[i], spell, fused);
                if damage > 0 {
                    let kind = if spell == Spell::Poison { "poison" } else { "fire" };
                    poisoned |= spell == Spell::Poison;
                    burns.push(json!({ "x": x, "y": y, "damage": damage, "step": steps, "kind": kind }));
                    if self.wizards[i].hp == 0 { break; }
                }
            }
        }
        path.truncate(steps + 1);
        self.move_points -= spent;
        self.expire_terrain();
        self.seq += 1;
        let (x, y) = *path.last().unwrap();
        let action = json!({ "k": "move", "who": by, "x": x, "y": y, "cost": spent, "path": path, "burns": burns, "poisoned": poisoned, "soaked": soaked });
        self.note(action.clone());
        if self.wizards[i].hp == 0 {
            self.note(json!({ "k": "down", "who": by }));
            if !self.check_over() { self.advance_turn(); }
        }
        self.last = Some(action);
        Ok(())
    }

    fn conductive(&self, (x, y): (i32, i32)) -> bool {
        matches!(self.map.tile_at(x, y), Some(Tile::Water | Tile::Ice))
            || self.terrain.iter().any(|effect| (effect.x, effect.y) == (x, y) && effect.spell == Spell::Water)
    }

    pub fn attack(&mut self, by: &str, target: &str, spell: Spell, rng: &mut impl Rng) -> Result<(), String> {
        if self.current() != Some(by) {
            return Err("it isn't your turn".into());
        }
        if target == by {
            return Err("a wizard can't target themself".into());
        }
        let i = self.wizards.iter().position(|w| w.key == by).unwrap();
        let t = self
            .wizards
            .iter()
            .position(|w| w.key == target && w.hp > 0)
            .ok_or("that wizard isn't standing")?;
        if Self::allied(self.wizards[i].team, self.wizards[t].team) {
            return Err("that wizard is your ally".into());
        }
        if let Some(reason) = self.spell_obstacle(&self.wizards[i], (self.wizards[t].x, self.wizards[t].y), spell) {
            return Err(reason.into());
        }
        if self.attack_used {
            return Err("already attacked this turn".into());
        }
        let fused = self.wizards[i].deck.play_card(Card::Spell(spell))?;
        self.attack_used = true;
        let caster_accuracy = self.wizards[i].accuracy_bonus;
        let height_bonus = self.height_bonus(&self.wizards[i], &self.wizards[t]);
        let accuracy = caster_accuracy + if fused { FUSION_ACCURACY } else { 0 };
        let chance = spell.hit_chance(accuracy, height_bonus);
        let (name, die, rolled_damage, edge_roll) = spell.roll(rng, chance);
        self.wizards[i].gain_accuracy();
        let blocked = rolled_damage > 0 && self.wizards[t].block_spell();
        let position = (self.wizards[t].x, self.wizards[t].y);
        let hit = !blocked && rolled_damage > 0;
        let wet_combo = hit && self.wizards[t].wet_turns > 0 && matches!(spell, Spell::Lightning | Spell::Freeze);
        let conducts = spell == Spell::Lightning && hit
            && (wet_combo || self.conductive(position));
        if wet_combo {
            self.wizards[t].wet_turns = 0;
        }
        let damage = if !hit {
            0
        } else {
            let damage = if fused && spell == Spell::ArcaneBlade {
                rolled_damage + SPEAR_BONUS_DAMAGE
            } else {
                spell_damage(rolled_damage + if conducts { CONDUCTION_DAMAGE } else { 0 }, fused)
            };
            if spell == Spell::Fireball && fused && die == 20 {
                damage.min(FUSED_FIREBALL_CRIT_CAP)
            } else {
                damage
            }
        };
        let mut extinguished = false;
        if spell == Spell::Water && damage > 0 {
            extinguished = std::mem::take(&mut self.wizards[t].burning);
            self.terrain.retain(|effect| {
                let fire = effect.spell == Spell::Fireball && (effect.x, effect.y) == position;
                extinguished |= fire;
                !fire
            });
        }
        let soaked = spell == Spell::Water && hit && self.wizards[t].hp > damage;
        if soaked {
            // Leave time for the caster to follow up in a two-player match.
            self.wizards[t].wet_turns = WET_TURNS;
        }
        let chill_penalty = if spell == Spell::Freeze && hit && self.wizards[t].hp > damage {
            if wet_combo { 2 } else { 1 }
        } else { 0 };
        self.wizards[t].chill_penalty = self.wizards[t].chill_penalty.max(chill_penalty);
        let poisoned = spell == Spell::Poison && damage > 0 && self.wizards[t].hp > damage;
        if poisoned { self.wizards[t].poison_turns = POISON_TURNS; }
        let hp_before = self.wizards[t].hp;
        self.wizards[t].hp = (hp_before - damage).max(0);
        self.seq += 1;
        let action = json!({
            "k": "attack", "seq": self.seq,
            "caster_pos": [self.wizards[i].x, self.wizards[i].y],
            "target_pos": [self.wizards[t].x, self.wizards[t].y],
            "hp_before": hp_before, "hp_after": self.wizards[t].hp, "caster_hp": self.wizards[i].hp,
            "by": by,
            "target": target,
            "damage": damage,
            "die": die, "critical": die == 20, "height_bonus": height_bonus, "hit_chance": chance,
            "edge_roll": edge_roll, "edge_needed": chance % 5,
            "spell": name, "fused": fused, "conducts": conducts, "extinguished": extinguished,
            "wet_combo": wet_combo, "soaked": soaked, "chill_penalty": chill_penalty, "poisoned": poisoned, "blocked": blocked,
        });
        self.note(action.clone());
        if self.wizards[t].hp == 0 {
            self.note(json!({ "k": "down", "who": target }));
            self.check_over();
        }
        self.last = Some(action);
        Ok(())
    }

    pub fn shield(&mut self, by: &str) -> Result<(), String> {
        if self.current() != Some(by) {
            return Err("it isn't your turn".into());
        }
        if self.attack_used {
            return Err("already cast a spell this turn".into());
        }
        let wizard = &mut self.wizards[self.turn];
        if wizard.shielded && wizard.deck.fused != Some(Card::Shield) {
            return Err("your shield is already active".into());
        }
        let fused = wizard.deck.play_card(Card::Shield)?;
        wizard.gain_accuracy();
        wizard.shielded = true;
        wizard.reinforced_shield = fused;
        self.attack_used = true;
        self.seq += 1;
        let action = json!({ "k": "shield", "who": by, "seq": self.seq, "fused": fused });
        self.note(action.clone());
        self.last = Some(action);
        Ok(())
    }

    /// A turn nobody took in time ends, like a player ending it by hand.
    pub fn end_turn(&mut self, who: Option<&str>) {
        if self.phase != Phase::Playing {
            return;
        }
        self.last = None;
        let key = who.unwrap_or(self.wizards[self.turn].key.as_str());
        self.note(json!({ "k": if who.is_some() { "end" } else { "skip" }, "who": key }));
        self.advance_turn();
        self.seq += 1;
    }

    pub fn expire_turn(&mut self, now: Instant) -> bool {
        if self.phase != Phase::Playing || now < self.turn_deadline {
            return false;
        }
        self.end_turn(None);
        true
    }

    pub fn end_by_player(&mut self, by: &str) -> Result<(), String> {
        if self.current() != Some(by) {
            return Err("it isn't your turn".into());
        }
        self.end_turn(Some(by));
        Ok(())
    }

    /// Leaving mid-game is losing it.
    pub fn forfeit(&mut self, key: &str) {
        if self.phase != Phase::Playing {
            return;
        }
        let Some(i) = self.wizards.iter().position(|w| w.key == key && w.hp > 0) else {
            return;
        };
        let turning = self.turn == i;
        self.wizards[i].hp = 0;
        self.last = None;
        self.note(json!({ "k": "left", "who": key }));
        self.seq += 1;
        if !self.check_over() && turning {
            self.advance_turn();
        }
    }

    fn advance_turn(&mut self) {
        self.wizards[self.turn].deck.discard_hand();
        self.turn_deadline = Instant::now() + TURN_LIMIT;
        self.move_points = MOVE_POINTS;
        self.attack_used = false;
        let n = self.wizards.len();
        loop {
            let Some((step, next)) = (1..=n)
                .map(|step| (step, (self.turn + step) % n))
                .find(|&(_, next)| self.wizards[next].hp > 0)
            else { return; };
            self.turn = next;
            self.turn_serial += step as u64;
            self.expire_terrain();
            let wizard = &mut self.wizards[next];
            if std::mem::take(&mut wizard.reinforced_shield) { wizard.shielded = false; }
            wizard.wet_turns = wizard.wet_turns.saturating_sub(1);
            let burning = std::mem::take(&mut wizard.burning);
            let poisoned = wizard.poison_turns > 0;
            wizard.poison_turns = wizard.poison_turns.saturating_sub(1);
            let burn_damage = if burning { BURN_DAMAGE.min(wizard.hp) } else { 0 };
            wizard.hp -= burn_damage;
            let poison_damage = if poisoned { POISON_DAMAGE.min(wizard.hp) } else { 0 };
            wizard.hp -= poison_damage;
            let down = wizard.hp == 0;
            let who = wizard.key.clone();
            if !down {
                self.move_points -= std::mem::take(&mut wizard.chill_penalty);
            }
            if burn_damage > 0 {
                self.note(json!({ "k": "burn_tick", "who": who, "damage": burn_damage }));
            }
            if poison_damage > 0 {
                self.note(json!({ "k": "poison_tick", "who": who, "damage": poison_damage }));
            }
            if down {
                self.note(json!({ "k": "down", "who": who }));
                if self.check_over() { return; }
                continue;
            }
            self.wizards[next].deck.draw_hand();
            return;
        }
    }


    fn check_over(&mut self) -> bool {
        let standing: Vec<&Wizard> = self.wizards.iter().filter(|w| w.hp > 0).collect();
        if standing.len() > 1 && !standing.iter().all(|w| Self::allied(w.team, standing[0].team)) {
            return false;
        }
        self.winner = standing.first().map(|w| w.key.clone());
        self.phase = Phase::Over;
        self.last = None;
        self.seq += 1;
        if let Some(w) = self.winner.clone() {
            self.note(json!({ "k": "win", "who": w, "team": self.wizards.iter().find(|wizard| wizard.key == w).and_then(|wizard| wizard.team) }));
        }
        true
    }

    fn note(&mut self, line: Value) {
        self.log.push(line);
        if self.log.len() > LOG_LINES {
            self.log.remove(0);
        }
    }

    pub fn state_for(&self, viewer: &str) -> Value {
        self.personalize(self.state(), viewer)
    }

    // Only the current player receives projections. Their spell list reveals their hand.
    pub fn personalize(&self, mut state: Value, viewer: &str) -> Value {
        if self.current() == Some(viewer) {
            let reachable = self.reachable();
            state["reachable"] = json!(reachable.iter().map(|((x, y), &c)| [*x, *y, c]).collect::<Vec<_>>());
            state["targets"] = json!(self.targets());
            state["move_targets"] = json!(self.move_targets(&reachable));
            if !self.attack_used {
                let hand = &self.wizards[self.turn].deck.hand;
                let spells = [Spell::Fireball, Spell::Freeze, Spell::Poison, Spell::Lightning, Spell::Water];
                state["terrain_targets"] = json!(spells.into_iter()
                    .filter(|spell| hand.contains(&Card::Spell(*spell)))
                    .map(|spell| {
                        let tiles: Vec<_> = (0..self.map.height as i32).flat_map(|y| (0..self.map.width as i32).map(move |x| (x, y)))
                            .filter(|&(x, y)| self.terrain_obstacle(x, y, spell).is_none())
                            .map(|(x, y)| {
                                let (tiles, explosion, neutralized) = self.terrain_area(x, y, spell);
                                let steamed = self.steam_tiles(spell, &tiles);
                                (x, y, tiles, explosion, neutralized, steamed)
                            }).collect();
                        (spell.name(), tiles)
                    }).collect::<std::collections::HashMap<_, _>>());
            }
        }
        if let Some(cards) = self.cards_for(viewer) {
            state["cards"] = cards;
        }
        state
    }

    pub fn cards_for(&self, viewer: &str) -> Option<Value> {
        self.wizards.iter().find(|w| w.key == viewer).map(|wizard| {
            let mut draw_cards: Vec<_> = wizard.deck.draw.iter().map(|card| card.name()).collect();
            draw_cards.sort_unstable();
            let (played, unused): (Vec<_>, Vec<_>) = wizard.deck.discard.iter()
                .partition(|(_, played)| *played);
            json!({
                "hand": if self.current() == Some(viewer) {
                    wizard.deck.hand.iter().map(|card| card.name()).collect::<Vec<_>>()
                } else { Vec::new() },
                "fused": if self.current() == Some(viewer) { wizard.deck.fused.map(Card::name) } else { None },
                "draw": wizard.deck.draw.len(),
                "discard": wizard.deck.discard.len(),
                "draw_cards": draw_cards,
                "played": played.into_iter().map(|(card, _)| card.name()).collect::<Vec<_>>(),
                "unused": unused.into_iter().map(|(card, _)| card.name()).collect::<Vec<_>>(),
            })
        })
    }

    pub fn state(&self) -> Value {
        json!({
            "t": "state",
            "seq": self.seq,
            "phase": match self.phase {
                Phase::Lobby => "lobby",
                Phase::Playing => "playing",
                Phase::Over => "over",
            },
            "arena": self.map.name, "map": self.map.to_json(),
            "elevations": self.map.elevations,
            "wizards": self.wizards.iter().map(|w| json!({
                "key": w.key, "hp": w.hp, "initiative": w.initiative, "team": w.team,
                "x": w.x, "y": w.y, "accuracy_bonus": w.accuracy_bonus, "chilled": w.chill_penalty > 0, "chill_penalty": w.chill_penalty, "wet": w.wet_turns > 0, "wet_turns": w.wet_turns, "poison_turns": w.poison_turns, "burning": w.burning, "shielded": w.shielded, "reinforced_shield": w.reinforced_shield,
            })).collect::<Vec<_>>(),
            "turn": self.current(),
            "turn_remaining_ms": (self.phase == Phase::Playing)
                .then(|| self.turn_deadline.saturating_duration_since(Instant::now()).as_millis()),
            "move_points": self.move_points,
            "attack_used": self.attack_used,
            "terrain": self.terrain.iter().map(|effect| json!({
                "x": effect.x, "y": effect.y,
                "kind": match effect.spell {
                    Spell::Freeze if self.map.tile_at(effect.x, effect.y) == Some(Tile::Ice) => "ice",
                    Spell::Freeze => "frost", Spell::Poison => "poison", Spell::Water => "puddle", _ => "fire",
                },
                "owner_index": effect.owner, "fused": effect.fused,
                "turns": effect.expires.saturating_sub(self.turn_serial),
            })).collect::<Vec<_>>(),
            "steam": self.steam.keys().collect::<Vec<_>>(),
            "log": self.log,
            "last": self.last,
            "winner": self.winner,
            "winner_team": self.wizards.iter().find(|w| Some(&w.key) == self.winner.as_ref()).and_then(|w| w.team),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Combat fixtures choose their card explicitly so dice and terrain tests
    // do not depend on the shuffled opening hand.
    fn hold_card(game: &mut Game, card: Card) {
        let deck = &mut game.wizards[game.turn].deck;
        if !deck.hand.contains(&card) {
            deck.hand.push(card);
        }
    }

    fn keys(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("w{i}")).collect()
    }

    #[test]
    fn players_can_inspect_their_piles_without_revealing_draw_order() {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(7)).unwrap();
        let first = game.wizards[0].key.clone();
        game.wizards[0].deck.draw = vec![Card::Shield, Card::Spell(Spell::Fireball)];
        game.wizards[0].deck.hand = vec![Card::Shield, Card::Spell(Spell::Freeze)];
        game.shield(&first).unwrap();
        let cards = &game.state_for(&first)["cards"];
        assert_eq!(cards["draw_cards"], json!(["fireball", "shield"]));
        assert_eq!(cards["played"], json!(["shield"]));
        assert_eq!(cards["unused"], json!([]));

        game.end_by_player(&first).unwrap();
        let cards = &game.state_for(&first)["cards"];
        assert_eq!(cards["played"], json!(["shield"]));
        assert_eq!(cards["unused"], json!(["freeze"]));
        assert_eq!(cards["discard"], 2);
        assert!(game.state().get("cards").is_none());
    }

    #[test]
    fn hands_are_private_and_rotate_through_the_discard_pile() {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(7)).unwrap();
        let first = game.wizards[0].key.clone();
        let second = game.wizards[1].key.clone();
        let stats = |game: &Game, viewer: &str| {
            let cards = &game.state_for(viewer)["cards"];
            (cards["hand"].as_array().unwrap().len(),
             cards["draw"].as_u64().unwrap(), cards["discard"].as_u64().unwrap())
        };
        assert_eq!(stats(&game, &first), (3, 11, 0));
        assert_eq!(stats(&game, &second), (0, 14, 0));
        assert!(game.state_for("spectator").get("cards").is_none());

        for _ in 0..4 {
            game.end_by_player(&first).unwrap();
            assert_eq!(stats(&game, &first).0, 0);
            assert_eq!(stats(&game, &second).0, 3);
            game.end_by_player(&second).unwrap();
        }
        assert_eq!(stats(&game, &first), (3, 11, 0));
    }

    #[test]
    fn fusion_spends_both_copies_and_lowers_the_required_roll() {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(7)).unwrap();
        let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
        game.map = Map::arena(0);
        (game.wizards[0].x, game.wizards[0].y) = (4, 4);
        (game.wizards[1].x, game.wizards[1].y) = (5, 4);
        let fire = Card::Spell(Spell::Fireball);
        let freeze = Card::Spell(Spell::Freeze);
        game.wizards[0].deck.hand = vec![fire, freeze, fire];
        assert!(game.fuse_cards(&second, Card::Spell(Spell::Fireball)).is_err());
        assert!(game.fuse_cards(&first, Card::Spell(Spell::Freeze)).is_err());
        game.fuse_cards(&first, Card::Spell(Spell::Fireball)).unwrap();
        assert_eq!(game.state_for(&first)["cards"]["fused"], "fireball");
        assert!(game.state_for(&second)["cards"]["fused"].is_null());
        assert!(game.fuse_cards(&first, Card::Spell(Spell::Fireball)).is_err());
        assert!(game.cast_terrain(&first, -1, -1, Spell::Fireball).is_err());
        assert!(!game.attack_used);
        assert_eq!(game.wizards[0].deck.hand.len(), 3);

        // Use the same deterministic roll to verify the accuracy and damage bonuses.
        let mut hit = rand::rngs::mock::StepRng::new(0x8000_0000_8000_0000, 0);
        let base = Spell::Fireball.hit_chance(0, game.height_bonus(&game.wizards[0], &game.wizards[1]));
        let (_, rolled, damage, _) = Spell::Fireball.roll(&mut hit.clone(), base + FUSION_ACCURACY);
        assert_eq!(rolled, 11);
        game.attack(&first, &second, Spell::Fireball, &mut hit).unwrap();
        let cast = game.last.as_ref().unwrap();
        assert_eq!(cast["hit_chance"], base + FUSION_ACCURACY);
        assert_eq!(cast["damage"], spell_damage(damage, true));
        assert_eq!(cast["fused"], true);
        assert_eq!(game.wizards[0].deck.hand, vec![freeze]);
        assert_eq!(game.wizards[0].deck.discard, vec![(fire, true); 2]);
        game.end_by_player(&first).unwrap();
        assert!(game.wizards[0].deck.fused.is_none());
    }

    #[test]
    fn fused_fireball_critical_cannot_defeat_a_full_health_wizard() {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(7)).unwrap();
        let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (4, 4);
        (game.wizards[1].x, game.wizards[1].y) = (5, 4);
        game.wizards[0].deck.hand = vec![Card::Spell(Spell::Fireball); 2];
        let mut rng = (0..1000).map(StdRng::seed_from_u64).find(|rng| {
            let (_, die, damage, _) = Spell::Fireball.roll(&mut rng.clone(), 55);
            die == 20 && damage == 22
        }).unwrap();
        game.fuse_cards(&first, Card::Spell(Spell::Fireball)).unwrap();
        game.attack(&first, &second, Spell::Fireball, &mut rng).unwrap();
        assert_eq!(game.last.as_ref().unwrap()["damage"], 23);
        assert_eq!(game.wizards[1].hp, 1);
    }

    fn ground_combo_game() -> Game {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(19)).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (3, 5);
        (game.wizards[1].x, game.wizards[1].y) = (7, 5);
        game
    }

    #[test]
    fn puddle_soaks_on_entry_and_sets_up_ground_lightning() {
        let mut game = ground_combo_game();
        let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
        hold_card(&mut game, Card::Spell(Spell::Water));
        game.cast_terrain(&first, 5, 5, Spell::Water).unwrap();
        assert!(game.conductive((5, 5)));
        game.end_by_player(&first).unwrap();
        game.step(&second, 6, 5).unwrap();
        assert_eq!(game.wizards[1].wet_turns, WET_TURNS);
        game.end_by_player(&second).unwrap();
        assert!(game.terrain.is_empty());
        hold_card(&mut game, Card::Spell(Spell::Lightning));
        game.cast_terrain(&first, 6, 5, Spell::Lightning).unwrap();
        assert_eq!(game.wizards[1].hp, MAX_HP - GROUND_LIGHTNING_DAMAGE - CONDUCTION_DAMAGE);
        assert_eq!(game.wizards[1].wet_turns, 0);
    }

    #[test]
    fn freeze_replaces_only_the_acid_tiles_in_its_footprint() {
        let mut game = ground_combo_game();
        let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
        hold_card(&mut game, Card::Spell(Spell::Poison));
        game.cast_terrain(&first, 5, 5, Spell::Poison).unwrap();
        game.end_by_player(&first).unwrap();
        hold_card(&mut game, Card::Spell(Spell::Freeze));
        game.cast_terrain(&second, 6, 5, Spell::Freeze).unwrap();
        assert!(game.terrain.iter().any(|e| (e.x, e.y) == (4, 5) && e.spell == Spell::Poison));
        assert!(game.terrain.iter().any(|e| (e.x, e.y) == (5, 5) && e.spell == Spell::Freeze));
        assert_eq!(game.movement_cost(0, 5, 5), 2);
        assert_eq!(game.last.as_ref().unwrap()["solidified"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn fire_and_puddles_leave_temporary_fireball_cover_in_either_order() {
        for (first_spell, second_spell) in [(Spell::Fireball, Spell::Water), (Spell::Water, Spell::Fireball)] {
            let mut game = ground_combo_game();
            let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
            hold_card(&mut game, Card::Spell(first_spell));
            game.cast_terrain(&first, 5, 5, first_spell).unwrap();
            game.end_by_player(&first).unwrap();
            hold_card(&mut game, Card::Spell(second_spell));
            game.cast_terrain(&second, 6, 5, second_spell).unwrap();
            assert!(game.steam.contains_key(&(5, 5)));
            assert!(!game.terrain.iter().any(|e| (e.x, e.y) == (5, 5)));
            assert_eq!(game.spell_obstacle(&game.wizards[0], (7, 5), Spell::Fireball), Some("blocked by steam"));
            assert_eq!(game.spell_obstacle(&game.wizards[0], (6, 5), Spell::Water), None);
            game.end_by_player(&second).unwrap();
            assert!(game.steam.contains_key(&(5, 5)));
            game.end_by_player(&first).unwrap();
            assert_eq!(game.spell_obstacle(&game.wizards[0], (7, 5), Spell::Fireball), None);
        }
    }

    #[test]
    fn ground_lightning_hits_diagonals_and_preserves_existing_terrain() {
        let mut game = Game::default();
        game.start(&keys(4), &mut StdRng::seed_from_u64(7)).unwrap();
        let caster = game.wizards[0].key.clone();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        for (wizard, (x, y)) in game.wizards.iter_mut().zip([(3, 5), (5, 5), (6, 6), (5, 6)]) {
            (wizard.x, wizard.y) = (x, y);
        }
        game.map.grid[5][5] = Tile::Ice;
        game.terrain.push(TerrainEffect {
            cast_id: 1, owner: 0, x: 5, y: 5, spell: Spell::Freeze, fused: false, expires: 20,
        });
        game.wizards[1].wet_turns = 2;
        game.wizards[2].wet_turns = 2;
        game.wizards[2].shielded = true;
        assert_eq!(game.terrain_footprint(5, 5, Spell::Lightning),
            vec![(5, 5), (4, 4), (6, 4), (4, 6), (6, 6)]);
        hold_card(&mut game, Card::Spell(Spell::Lightning));
        game.cast_terrain(&caster, 5, 5, Spell::Lightning).unwrap();

        assert_eq!(game.wizards[1].hp, MAX_HP - GROUND_LIGHTNING_DAMAGE - CONDUCTION_DAMAGE);
        assert_eq!(game.wizards[1].wet_turns, 0);
        assert_eq!(game.wizards[2].hp, MAX_HP);
        assert_eq!(game.wizards[2].wet_turns, 2);
        assert!(!game.wizards[2].shielded);
        assert_eq!(game.wizards[3].hp, MAX_HP);
        assert_eq!(game.terrain.len(), 1);
        assert_eq!(game.terrain[0].spell, Spell::Freeze);
        assert_eq!(game.last.as_ref().unwrap()["affected"][1]["blocked"], true);
    }

    #[test]
    fn wet_combos_work_on_the_casters_next_turn() {
        for followup in [Spell::Lightning, Spell::Freeze] {
            let mut game = Game::default();
            game.start(&keys(2), &mut StdRng::seed_from_u64(7)).unwrap();
            let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
            game.map = Map::new(MAP_SIZE, MAP_SIZE);
            (game.wizards[0].x, game.wizards[0].y) = (4, 4);
            (game.wizards[1].x, game.wizards[1].y) = (5, 4);
            let mut hit = rand::rngs::mock::StepRng::new(0x8000_0000_8000_0000, 0);
            hold_card(&mut game, Card::Spell(Spell::Water));
            game.attack(&first, &second, Spell::Water, &mut hit).unwrap();
            assert_eq!(game.state()["wizards"][1]["wet"], true);
            game.end_by_player(&first).unwrap();
            game.end_by_player(&second).unwrap();
            assert_eq!(game.targets()[0]["wet"], true);

            hold_card(&mut game, Card::Spell(followup));
            let conductive = game.conductive((5, 4));
            assert!(!conductive);
            let chance = followup.hit_chance(game.wizards[0].accuracy_bonus, 0);
            let (_, _, base, _) = followup.roll(&mut hit.clone(), chance);
            game.attack(&first, &second, followup, &mut hit).unwrap();
            let cast = game.last.as_ref().unwrap();
            assert_eq!(cast["wet_combo"], true);
            assert_eq!(game.wizards[1].wet_turns, 0);
            let lightning = followup == Spell::Lightning;
            assert_eq!(cast["damage"], base + if lightning { 3 } else { 0 });
            game.end_by_player(&first).unwrap();
            assert_eq!(game.move_points, MOVE_POINTS - if lightning { 0 } else { 2 });
        }
    }

    #[test]
    fn shielded_followup_does_not_consume_wet_before_it_expires() {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(7)).unwrap();
        let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (4, 4);
        (game.wizards[1].x, game.wizards[1].y) = (5, 4);
        let mut hit = rand::rngs::mock::StepRng::new(0x8000_0000_8000_0000, 0);
        hold_card(&mut game, Card::Spell(Spell::Water));
        game.attack(&first, &second, Spell::Water, &mut hit).unwrap();
        game.end_by_player(&first).unwrap();
        hold_card(&mut game, Card::Shield);
        game.shield(&second).unwrap();
        game.end_by_player(&second).unwrap();
        hold_card(&mut game, Card::Spell(Spell::Lightning));
        game.attack(&first, &second, Spell::Lightning, &mut hit).unwrap();
        assert_eq!(game.last.as_ref().unwrap()["wet_combo"], false);
        assert_eq!(game.wizards[1].wet_turns, 1);
        game.end_by_player(&first).unwrap();
        assert_eq!(game.wizards[1].wet_turns, 0);
    }

    #[test]
    fn water_douses_fire_and_lightning_conducts_on_ice() {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(7)).unwrap();
        let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
        game.map = Map::arena(0);
        (game.wizards[0].x, game.wizards[0].y) = (4, 4);
        (game.wizards[1].x, game.wizards[1].y) = (5, 4);
        game.wizards[1].burning = true;
        game.terrain.push(TerrainEffect {
            cast_id: 0, owner: 1, x: 5, y: 4, spell: Spell::Fireball, fused: false, expires: 50,
        });
        hold_card(&mut game, Card::Spell(Spell::Water));
        let mut hit = rand::rngs::mock::StepRng::new(0x8000_0000_8000_0000, 0);
        game.attack(&first, &second, Spell::Water, &mut hit).unwrap();
        assert!(!game.wizards[1].burning);
        assert!(game.terrain.is_empty());
        assert_eq!(game.last.as_ref().unwrap()["extinguished"], true);

        game.end_by_player(&first).unwrap();
        game.map.grid[4][4] = Tile::Ice;
        hold_card(&mut game, Card::Spell(Spell::Lightning));
        let chance = Spell::Lightning.hit_chance(0, game.height_bonus(&game.wizards[1], &game.wizards[0]));
        let (_, _, damage, _) = Spell::Lightning.roll(&mut hit.clone(), chance);
        assert!(damage > 0);
        game.attack(&second, &first, Spell::Lightning, &mut hit).unwrap();
        assert_eq!(game.wizards[0].hp, MAX_HP - damage - 3);
        assert_eq!(game.last.as_ref().unwrap()["conducts"], true);
    }

    #[test]
    fn fused_ground_cast_boosts_impact_damage_and_keeps_its_footprint() {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(7)).unwrap();
        let first = game.wizards[0].key.clone();
        game.map = Map::arena(0);
        (game.wizards[0].x, game.wizards[0].y) = (4, 4);
        (game.wizards[1].x, game.wizards[1].y) = (5, 4);
        game.wizards[0].deck.hand = vec![Card::Spell(Spell::Fireball); 2];
        let (footprint, _, _) = game.terrain_area(5, 4, Spell::Fireball);

        game.fuse_cards(&first, Card::Spell(Spell::Fireball)).unwrap();
        game.cast_terrain(&first, 5, 4, Spell::Fireball).unwrap();
        assert_eq!(game.last.as_ref().unwrap()["fused"], true);
        assert_eq!(game.terrain.len(), footprint.len());
        assert!(game.terrain.iter().all(|effect| effect.fused));
        assert_eq!(game.wizards[1].hp, MAX_HP - spell_damage(IGNITE_DAMAGE, true));
        assert!(game.wizards[1].burning);
    }

    #[test]
    fn casting_checks_the_hand_and_discards_only_after_a_valid_target() {
        let mut rng = StdRng::seed_from_u64(7);
        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
        game.map = Map::arena(0);
        (game.wizards[0].x, game.wizards[0].y) = (4, 4);
        (game.wizards[1].x, game.wizards[1].y) = (5, 4);
        let fire = Card::Spell(Spell::Fireball);
        game.wizards[0].deck.hand = vec![fire, Card::Shield, Card::Spell(Spell::Poison)];
        assert!(game.cast_terrain(&first, -1, -1, Spell::Fireball).is_err());
        assert_eq!(game.attack(&first, &second, Spell::Freeze, &mut rng),
            Err("that spell card isn't in your hand".into()));
        assert_eq!(game.wizards[0].deck.hand.len(), 3);
        assert!(!game.attack_used);
        game.attack(&first, &second, Spell::Fireball, &mut rng).unwrap();
        assert_eq!(game.wizards[0].deck.discard, vec![(fire, true)]);
        assert_eq!(game.wizards[0].deck.hand.len(), 2);
        assert!(game.shield(&first).is_err());
    }

    #[test]
    fn initiative_orders_everyone_and_leaves_no_ties() {
        for seed in 0..200 {
            let mut g = Game::default();
            g.start(&keys(4), &mut StdRng::seed_from_u64(seed)).unwrap();
            let rolls: Vec<u8> = g.wizards.iter().map(|w| w.initiative).collect();
            assert!(rolls.windows(2).all(|p| p[0] > p[1]), "{rolls:?}");
            assert!(rolls.iter().all(|r| (1..=20).contains(r)));
            assert_eq!(g.current(), Some(g.wizards[0].key.as_str()));
        }
    }

    #[test]
    fn a_game_needs_two_to_four() {
        let rng = &mut StdRng::seed_from_u64(1);
        assert!(Game::default().start(&keys(1), rng).is_err());
        assert!(Game::default().start(&keys(5), rng).is_err());
        assert!(Game::default().start(&keys(2), rng).is_ok());
        assert!(Game::default().start(&keys(4), rng).is_ok());
    }

    #[test]
    fn three_player_initiative_does_not_fix_the_exposed_corner() {
        let mut exposed = [false; 3];
        for seed in 0..24 {
            let mut game = Game::default();
            game.start(&keys(3), &mut StdRng::seed_from_u64(seed)).unwrap();
            for (i, w) in game.wizards.iter().enumerate() {
                if game.wizards.iter().all(|other| other.x == w.x || other.y == w.y) {
                    exposed[i] = true;
                }
            }
        }
        assert_eq!(exposed, [true; 3]);
    }

    #[test]
    fn spawn_tiles_are_walkable_and_map_is_walled() {
        for seed in 0..50 {
            let mut g = Game::default();
            g.start(&keys(4), &mut StdRng::seed_from_u64(seed)).unwrap();
            for w in g.wizards.iter() {
                assert!(g.map.walkable(w.x, w.y), "spawn ({}, {}) not walkable", w.x, w.y);
            }
            assert!(!g.map.walkable(0, 0));
            assert!(g.map.walkable(5, 5));
        }
    }

    #[test]
    fn only_the_active_wizard_moves_and_attacks() {
        let rng = &mut StdRng::seed_from_u64(7);
        let mut g = Game::default();
        g.start(&keys(2), rng).unwrap();
        g.map = Map::arena(0);
        let (first, second) = (g.wizards[0].key.clone(), g.wizards[1].key.clone());
        assert!(g.step(&second, 3, 2).is_err());
        assert!(g.attack(&second, &first, Spell::Freeze, rng).is_err());
        assert!(g.step(&first, 3, 2).is_ok());
        assert_eq!(g.wizards[0].x, 3);
        assert!(g.attack(&first, &first, Spell::Freeze, rng).is_err());
        assert!(g.attack(&first, &second, Spell::Freeze, rng).is_err());
    }

    #[test]
    fn a_move_costs_points_and_blocks_unreachable_tiles() {
        let rng = &mut StdRng::seed_from_u64(11);
        let mut g = Game::default();
        g.start(&keys(4), rng).unwrap();
        g.map = Map::arena(0);
        let active = g.current().unwrap().to_string();
        let i = g.wizards.iter().position(|w| w.key == active).unwrap();
        let (sx, sy) = (g.wizards[i].x, g.wizards[i].y);
        let before = g.move_points;
        g.step(&active, sx + 1, sy).unwrap();
        assert_eq!(g.wizards[i].x, sx + 1);
        assert_eq!(g.move_points, before - 1);
        assert_eq!(g.state()["last"]["path"], json!([[sx, sy], [sx + 1, sy]]));
        assert!(g.step(&active, sx + 4, sy).is_err());
    }

    #[test]
    fn casting_consumes_the_attack_even_on_a_miss() {
        let rng = &mut StdRng::seed_from_u64(13);
        let mut g = Game::default();
        g.start(&keys(2), rng).unwrap();
        let (first, second) = (g.wizards[0].key.clone(), g.wizards[1].key.clone());
        g.wizards[0].x = 3;
        g.wizards[0].y = 3;
        g.wizards[1].x = 4;
        g.wizards[1].y = 3;
        let hp_before = g.wizards[1].hp;
        hold_card(&mut g, Card::Spell(Spell::Freeze));
        g.attack(&first, &second, Spell::Freeze, rng).unwrap();
        let dealt = hp_before - g.wizards[1].hp;
        assert!(dealt == 0 || (5..=7).contains(&dealt) || [10, 12, 14].contains(&dealt), "damage {dealt}");
        assert!(g.attack(&first, &second, Spell::Freeze, rng).is_err());
        g.end_by_player(&first).unwrap();
        assert_eq!(g.wizards[0].hp, 24);
    }

    #[test]
    fn shield_survives_misses_and_blocks_one_hit_and_its_effect() {
        let mut rng = StdRng::seed_from_u64(41);
        let mut g = Game::default();
        g.start(&keys(2), &mut rng).unwrap();
        let first = g.wizards[0].key.clone();
        let second = g.wizards[1].key.clone();
        (g.wizards[0].x, g.wizards[0].y) = (3, 5);
        (g.wizards[1].x, g.wizards[1].y) = (4, 5);
        assert!(g.shield(&second).is_err());
        hold_card(&mut g, Card::Shield);
        g.shield(&first).unwrap();
        assert!(g.attack(&first, &second, Spell::Freeze, &mut rng).is_err());
        g.end_by_player(&first).unwrap();

        let mut miss = rand::rngs::mock::StepRng::new(0, 0);
        hold_card(&mut g, Card::Spell(Spell::Freeze));
        g.attack(&second, &first, Spell::Freeze, &mut miss).unwrap();
        assert!(g.wizards[0].shielded);
        g.end_by_player(&second).unwrap();
        assert!(g.shield(&first).is_err());
        assert!(!g.attack_used);
        g.end_by_player(&first).unwrap();

        let mut hit = rand::rngs::mock::StepRng::new(0x8000_0000_8000_0000, 0);
        hold_card(&mut g, Card::Spell(Spell::Freeze));
        g.attack(&second, &first, Spell::Freeze, &mut hit).unwrap();
        assert_eq!(g.state()["last"]["blocked"], true);
        assert!(!g.wizards[0].shielded);
        assert_eq!(g.wizards[0].chill_penalty, 0);
        assert_eq!(g.wizards[0].hp, MAX_HP);
        g.end_by_player(&second).unwrap();
        assert_eq!(g.move_points, MOVE_POINTS);
        g.end_by_player(&first).unwrap();
        hold_card(&mut g, Card::Spell(Spell::Freeze));
        g.attack(&second, &first, Spell::Freeze, &mut hit).unwrap();
        assert!(g.wizards[0].hp < MAX_HP);
        assert_eq!(g.wizards[0].chill_penalty, 1);
    }

    #[test]
    fn every_matching_card_pair_can_fuse_and_consumes_two_copies() {
        for name in ["fireball", "freeze", "arcane_blade", "poison", "water", "lightning", "shield"] {
            let card = Card::parse(name).unwrap();
            let mut deck = SpellDeck::new(StdRng::seed_from_u64(7));
            deck.hand = vec![card];
            assert!(deck.fuse(card).is_err());
            deck.hand.push(card);
            deck.fuse(card).unwrap();
            assert_eq!(deck.play_card(card), Ok(true));
            assert!(deck.hand.is_empty());
            assert_eq!(deck.discard, vec![(card, true); 2]);
            assert_eq!(deck.fused, None);
        }
    }

    #[test]
    fn reinforced_shield_blocks_direct_and_ground_casts_until_the_owners_turn() {
        let mut game = Game::default();
        game.start(&keys(3), &mut StdRng::seed_from_u64(7)).unwrap();
        let players: Vec<_> = game.wizards.iter().map(|w| w.key.clone()).collect();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        for (wizard, (x, y)) in game.wizards.iter_mut().zip([(5, 5), (4, 5), (5, 4)]) {
            (wizard.x, wizard.y) = (x, y);
        }
        game.wizards[0].deck.hand = vec![Card::Shield; 2];
        game.fuse_cards(&players[0], Card::Shield).unwrap();
        game.shield(&players[0]).unwrap();
        assert!(game.wizards[0].reinforced_shield);
        assert_eq!(game.wizards[0].deck.discard, vec![(Card::Shield, true); 2]);
        game.end_by_player(&players[0]).unwrap();

        hold_card(&mut game, Card::Spell(Spell::ArcaneBlade));
        let mut hit = rand::rngs::mock::StepRng::new(0x8000_0000_8000_0000, 0);
        game.attack(&players[1], &players[0], Spell::ArcaneBlade, &mut hit).unwrap();
        assert_eq!(game.last.as_ref().unwrap()["blocked"], true);
        game.end_by_player(&players[1]).unwrap();

        hold_card(&mut game, Card::Spell(Spell::Fireball));
        game.cast_terrain(&players[2], 5, 5, Spell::Fireball).unwrap();
        assert_eq!(game.last.as_ref().unwrap()["affected"][0]["blocked"], true);
        assert_eq!(game.wizards[0].hp, MAX_HP);
        assert!(!game.wizards[0].burning);
        game.end_by_player(&players[2]).unwrap();
        assert!(!game.wizards[0].shielded);
        assert!(!game.wizards[0].reinforced_shield);
    }

    #[test]
    fn missed_spear_never_hurts_or_consumes_a_shield() {
        for shield in 0..=2 {
            for roll in 1..=3 {
                let mut g = ground_combo_game();
                g.wizards[1].x = 4;
                let (a, b) = (g.wizards[0].key.clone(), g.wizards[1].key.clone());
                g.wizards[1].shielded = shield > 0;
                g.wizards[1].reinforced_shield = shield == 2;
                let blade = Card::Spell(Spell::ArcaneBlade);
                g.wizards[0].deck.hand = vec![blade; 2];
                g.fuse_cards(&a, blade).unwrap();
                let mut rng = (0..1000).map(StdRng::seed_from_u64)
                    .find(|rng| Spell::ArcaneBlade.roll(&mut rng.clone(), 85).1 == roll)
                    .expect("a seed for each miss");
                g.attack(&a, &b, Spell::ArcaneBlade, &mut rng).unwrap();
                let cast = g.last.unwrap();
                assert_eq!(cast["die"], roll);
                assert_eq!(cast["damage"], 0);
                assert_eq!(g.wizards[1].hp, MAX_HP);
                assert_eq!(g.wizards[1].shielded, shield > 0);
                assert_eq!(g.wizards[1].reinforced_shield, shield == 2);
            }
        }
    }

    #[test]
    fn ground_impacts_respect_shields_and_every_cast_trains_accuracy() {
        for spell in [Spell::Fireball, Spell::Poison, Spell::Freeze, Spell::Lightning, Spell::Water] {
            for reinforced in [false, true] {
                let mut g = ground_combo_game();
                let (a, b) = (g.wizards[0].key.clone(), g.wizards[1].key.clone());
                g.wizards[0].deck.hand = vec![Card::Shield; 2];
                if reinforced { g.fuse_cards(&a, Card::Shield).unwrap(); }
                g.shield(&a).unwrap();
                assert_eq!(g.wizards[0].accuracy_bonus, 1);
                g.end_by_player(&a).unwrap();
                g.wizards[1].x = 5;
                hold_card(&mut g, Card::Spell(spell));
                assert!(g.cast_terrain(&b, 5, 5, spell).is_err());
                assert_eq!(g.wizards[1].accuracy_bonus, 0);
                g.cast_terrain(&b, 3, 5, spell).unwrap();
                assert_eq!(g.wizards[1].accuracy_bonus, 1);
                assert_eq!(g.last.as_ref().unwrap()["affected"][0]["blocked"], true);
                let target = &g.wizards[0];
                assert_eq!(target.hp, MAX_HP);
                assert_eq!(target.shielded, reinforced);
                assert!(!target.burning && target.poison_turns == 0 && target.wet_turns == 0);
            }
        }
    }

    #[test]
    fn fused_puddles_last_two_rounds_and_teammates_stay_dry() {
        let mut g = ground_combo_game();
        for w in &mut g.wizards { w.team = Some(1); }
        let a = g.wizards[0].key.clone();
        let water = Card::Spell(Spell::Water);
        g.wizards[0].deck.hand = vec![water; 2];
        g.fuse_cards(&a, water).unwrap();
        g.cast_terrain(&a, 6, 5, Spell::Water).unwrap();
        assert_eq!(g.wizards[1].wet_turns, 0);
        g.end_turn(None);
        let b = g.wizards[1].key.clone();
        g.step(&b, 6, 5).unwrap();
        assert_eq!(g.wizards[1].wet_turns, 0);
        g.end_turn(None);
        assert!(g.conductive((6, 5)));
        g.end_turn(None);
        g.end_turn(None);
        assert!(!g.conductive((6, 5)));
    }

    #[test]
    fn action_previews_are_private_and_match_the_hand() {
        let mut g = ground_combo_game();
        g.wizards[0].deck.hand = vec![Card::Shield, Card::Spell(Spell::Water), Card::Spell(Spell::Water)];
        let view = g.state_for(g.current().unwrap());
        assert_eq!(view["terrain_targets"].as_object().unwrap().len(), 1);
        assert!(view["terrain_targets"]["water"].is_array());
        for viewer in [&*g.wizards[1].key, "spectator"] {
            let view = g.state_for(viewer);
            for field in ["reachable", "terrain_targets", "targets", "move_targets"] {
                assert!(view.get(field).is_none());
            }
        }
    }

    #[test]
    fn arcane_spear_adds_three_damage_and_keeps_the_fusion_accuracy_bonus() {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(7)).unwrap();
        let (first, second) = (game.wizards[0].key.clone(), game.wizards[1].key.clone());
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (4, 4);
        (game.wizards[1].x, game.wizards[1].y) = (5, 4);
        game.wizards[0].deck.hand = vec![Card::Spell(Spell::ArcaneBlade); 2];
        game.fuse_cards(&first, Card::Spell(Spell::ArcaneBlade)).unwrap();
        let mut hit = rand::rngs::mock::StepRng::new(0x8000_0000_8000_0000, 0);
        let (_, _, base, _) = Spell::ArcaneBlade.roll(&mut hit.clone(), 85);
        game.attack(&first, &second, Spell::ArcaneBlade, &mut hit).unwrap();
        let cast = game.last.as_ref().unwrap();
        assert_eq!(cast["damage"], base + 3);
        assert_eq!(cast["hit_chance"], 85);
    }

    #[test]
    fn shield_can_be_played_more_than_three_times() {
        let mut rng = StdRng::seed_from_u64(54);
        let mut game = Game::default();
        let players = keys(2);
        game.start(&players, &mut rng).unwrap();
        let first = game.wizards[0].key.clone();
        let second = game.wizards[1].key.clone();
        (game.wizards[0].x, game.wizards[0].y) = (3, 3);
        (game.wizards[1].x, game.wizards[1].y) = (4, 3);
        let mut hit = rand::rngs::mock::StepRng::new(0x8000_0000_8000_0000, 0);
        for _ in 0..4 {
            hold_card(&mut game, Card::Shield);
            game.shield(&first).unwrap();
            game.end_by_player(&first).unwrap();
            hold_card(&mut game, Card::Spell(Spell::ArcaneBlade));
            game.attack(&second, &first, Spell::ArcaneBlade, &mut hit).unwrap();
            assert!(!game.wizards[0].shielded);
            game.end_by_player(&second).unwrap();
        }
        assert!(!game.attack_used);
    }

    #[test]
    fn freeze_cross_keeps_water_walkable_and_only_slows_enemy_movement_on_land() {
        let mut rng = StdRng::seed_from_u64(45);
        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (2, 4);
        (game.wizards[1].x, game.wizards[1].y) = (6, 4);
        game.map.grid[4][4] = Tile::Water;
        game.map.grid[5][4] = Tile::Water;
        let a = game.wizards[0].key.clone();
        let b = game.wizards[1].key.clone();
        hold_card(&mut game, Card::Spell(Spell::Freeze));
        game.cast_terrain(&a, 4, 4, Spell::Freeze).unwrap();
        assert_eq!(game.terrain.len(), 5);
        assert_eq!(game.map.tile_at(4, 4), Some(Tile::Ice));
        assert_eq!(game.map.tile_at(4, 5), Some(Tile::Ice));
        assert_eq!(game.map.tile_at(3, 4), Some(Tile::Grass));

        game.step(&a, 3, 4).unwrap();
        assert_eq!(game.wizards[0].hp, MAX_HP);
        assert_eq!(game.move_points, 2);
        game.end_by_player(&a).unwrap();
        assert_eq!(game.reachable().get(&(5, 4)), Some(&2));
        assert_eq!(game.reachable().get(&(4, 4)), Some(&3));
        game.step(&b, 4, 4).unwrap();
        assert_eq!(game.wizards[1].hp, MAX_HP);
        assert_eq!(game.wizards[1].chill_penalty, 0);
        assert_eq!(game.move_points, 0);
        assert_eq!(game.state()["last"]["cost"], 3);
        game.end_by_player(&b).unwrap();
        assert_eq!(game.terrain.len(), 5);
        game.end_by_player(&a).unwrap();
        game.step(&b, 6, 4).unwrap();
        game.end_by_player(&b).unwrap();
        assert!(game.terrain.is_empty());
        assert_eq!(game.map.tile_at(4, 4), Some(Tile::Water));
        assert_eq!(game.map.tile_at(5, 4), Some(Tile::Grass));
    }


    #[test]
    fn frozen_water_opens_a_crossing_and_melts_after_it_is_vacated() {
        let mut rng = StdRng::seed_from_u64(37);
        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        let a = game.wizards[0].key.clone();
        let b = game.wizards[1].key.clone();
        (game.wizards[0].x, game.wizards[0].y) = (2, 2);
        (game.wizards[1].x, game.wizards[1].y) = (5, 2);
        game.map.grid[2][4] = Tile::Water;
        assert!(!game.map.walkable(4, 2));
        assert!(game.cast_terrain(&a, 4, 2, Spell::Fireball).is_err());
        hold_card(&mut game, Card::Spell(Spell::Freeze));
        game.cast_terrain(&a, 4, 2, Spell::Freeze).unwrap();
        assert!(game.map.walkable(4, 2));
        assert_eq!(game.wizards[1].hp, MAX_HP - FROST_DAMAGE);
        assert_eq!(game.wizards[1].chill_penalty, 0);
        assert!(game.shield(&a).is_err());
        game.end_by_player(&a).unwrap();
        game.step(&b, 4, 2).unwrap();
        game.end_by_player(&b).unwrap();
        assert_eq!(game.map.tile_at(4, 2), Some(Tile::Ice));
        game.end_by_player(&a).unwrap();
        game.step(&b, 5, 2).unwrap();
        assert_eq!(game.map.tile_at(4, 2), Some(Tile::Ice));
        game.end_by_player(&b).unwrap();
        assert_eq!(game.map.tile_at(4, 2), Some(Tile::Water));
    }

    #[test]
    fn poison_bolt_ticks_twice_and_shield_blocks_the_status() {
        let mut rng = StdRng::seed_from_u64(35);
        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (4, 4);
        (game.wizards[1].x, game.wizards[1].y) = (5, 4);
        let a = game.wizards[0].key.clone();
        let b = game.wizards[1].key.clone();
        let mut hit = rand::rngs::mock::StepRng::new(0x8000_0000_8000_0000, 0);
        game.wizards[1].shielded = true;
        hold_card(&mut game, Card::Spell(Spell::Poison));
        game.attack(&a, &b, Spell::Poison, &mut hit).unwrap();
        assert_eq!(game.wizards[1].poison_turns, 0);
        game.end_by_player(&a).unwrap();
        game.end_by_player(&b).unwrap();
        hold_card(&mut game, Card::Spell(Spell::Poison));
        game.attack(&a, &b, Spell::Poison, &mut hit).unwrap();
        let after_hit = game.wizards[1].hp;
        assert!(after_hit < MAX_HP);
        for tick in 1..=2 {
            game.end_by_player(&a).unwrap();
            assert_eq!(game.wizards[1].hp, after_hit - tick * POISON_DAMAGE);
            game.end_by_player(&b).unwrap();
        }
        game.end_by_player(&a).unwrap();
        assert_eq!(game.wizards[1].hp, after_hit - 2 * POISON_DAMAGE);
    }

    #[test]
    fn poison_cloud_damages_on_contact_and_once_at_turn_start() {
        let mut rng = StdRng::seed_from_u64(36);
        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (4, 3);
        (game.wizards[1].x, game.wizards[1].y) = (3, 4);
        let a = game.wizards[0].key.clone();
        let b = game.wizards[1].key.clone();
        hold_card(&mut game, Card::Spell(Spell::Poison));
        game.cast_terrain(&a, 4, 4, Spell::Poison).unwrap();
        game.end_by_player(&a).unwrap();
        game.step(&b, 4, 4).unwrap();
        assert_eq!(game.wizards[1].poison_turns, 1);
        assert_eq!(game.wizards[1].hp, MAX_HP - 3 * POISON_DAMAGE);
        game.end_by_player(&b).unwrap();
        assert!(!game.terrain.is_empty());
        game.end_by_player(&a).unwrap();
        assert_eq!(game.wizards[1].hp, MAX_HP - 4 * POISON_DAMAGE);
        game.end_by_player(&b).unwrap();
        assert!(game.terrain.is_empty());
        game.end_by_player(&a).unwrap();
        assert_eq!(game.wizards[1].hp, MAX_HP - 4 * POISON_DAMAGE);
    }


    #[test]
    fn projected_attacks_use_the_destination_height_and_cover() {
        let mut rng = StdRng::seed_from_u64(34);
        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (3, 4);
        (game.wizards[1].x, game.wizards[1].y) = (7, 4);
        game.map.elevations[4][4] = 1;
        game.map.elevations[4][5] = 2;
        let projected = |game: &Game| {
            game.move_targets(&game.reachable()).into_iter()
                .find(|tile| tile[0] == 5 && tile[1] == 4).unwrap()
        };
        assert_eq!(projected(&game)[2], json!([[1, [9, 7, null, 6, 5, 8]]]));
        game.map.grid[4][6] = Tile::Tree;
        assert_eq!(projected(&game)[2], json!([[1, [null, 7, null, 6, 5, 8]]]));
    }


    #[test]
    fn d20_natural_rolls_and_high_ground_change_spell_outcomes() {
        let mut rng = StdRng::seed_from_u64(27);
        let mut saw = [false; 3];
        for _ in 0..200 {
            let (_, die, damage, _) = Spell::Fireball.roll(&mut rng, 50);
            match die {
                1..=10 => {
                    assert_eq!(damage, 0);
                    saw[0] = true;
                }
                11..=19 => {
                    assert!((8..=11).contains(&damage));
                    saw[1] = true;
                }
                20 => {
                    assert!([16, 18, 20, 22].contains(&damage));
                    saw[2] = true;
                }
                _ => unreachable!(),
            }
        }
        assert!(saw.into_iter().all(|value| value));

        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        let caster = &game.wizards[0];
        let target = &game.wizards[1];
        for (level, bonus) in [(0, 0), (1, 5), (2, 10)] {
            game.map.elevations[caster.y as usize][caster.x as usize] = level;
            assert_eq!(game.height_bonus(caster, target), bonus);
            assert_eq!(game.height_bonus(target, caster), 0);
            assert_eq!(game.targets()[0]["height_bonus"], bonus);
        }
    }

    #[test]
    fn terrain_can_be_cast_under_a_rival_and_applies_on_contact() {
        let mut rng = StdRng::seed_from_u64(42);
        for spell in [Spell::Fireball, Spell::Poison] {
            let mut game = Game::default();
            game.start(&keys(2), &mut rng).unwrap();
            game.map = Map::new(MAP_SIZE, MAP_SIZE);
            (game.wizards[0].x, game.wizards[0].y) = (4, 4);
            (game.wizards[1].x, game.wizards[1].y) = (5, 4);
            let caster = game.wizards[0].key.clone();
            let rival = game.wizards[1].key.clone();
            assert!(game.cast_terrain(&caster, 4, 4, spell).is_err());
            if spell == Spell::Fireball {
                game.wizards[1].hp = IGNITE_DAMAGE;
            }
            hold_card(&mut game, Card::Spell(spell));
            game.cast_terrain(&caster, 5, 4, spell).unwrap();
            assert_eq!(game.state()["last"]["affected"][0]["who"], rival);
            if spell == Spell::Fireball {
                assert_eq!(game.wizards[1].hp, 0);
                assert_eq!(game.winner.as_deref(), Some(caster.as_str()));
            } else {
                assert_eq!(game.wizards[1].hp, MAX_HP - POISON_DAMAGE);
                assert_eq!(game.wizards[1].poison_turns, 1);
            }
        }
    }


    #[test]
    fn fire_and_frost_neutralize_only_overlapping_tiles_and_still_deal_contact_damage() {
        let mut rng = StdRng::seed_from_u64(48);
        for (first, second, expected_damage) in [
            (Spell::Fireball, Spell::Freeze, FROST_DAMAGE),
            (Spell::Freeze, Spell::Fireball, IGNITE_DAMAGE),
        ] {
            let mut game = Game::default();
            game.start(&keys(3), &mut rng).unwrap();
            game.map = Map::new(MAP_SIZE, MAP_SIZE);
            for (wizard, (x, y)) in game.wizards.iter_mut().zip([(2, 4), (6, 4), (4, 4)]) {
                (wizard.x, wizard.y) = (x, y);
            }
            let a = game.wizards[0].key.clone();
            let b = game.wizards[1].key.clone();
            hold_card(&mut game, Card::Spell(first));
            game.cast_terrain(&a, 4, 4, first).unwrap();
            game.end_by_player(&a).unwrap();
            let before = game.wizards[2].hp;
            hold_card(&mut game, Card::Spell(second));
            game.cast_terrain(&b, 5, 4, second).unwrap();
            assert_eq!(game.wizards[2].hp, before - expected_damage);
            assert_eq!(game.wizards[2].burning, first == Spell::Fireball);
            assert_eq!(game.state()["last"]["neutralized"].as_array().unwrap().len(), 2);
            assert!(game.terrain.iter().all(|e| ![(4, 4), (5, 4)].contains(&(e.x, e.y))));
            assert!(game.terrain.iter().any(|e| (e.x, e.y, e.spell) == (3, 4, first)));
            assert!(game.terrain.iter().any(|e| (e.x, e.y, e.spell) == (5, 5, second)));
        }
    }

    #[test]
    fn fire_thaws_frozen_water_after_its_occupant_steps_off() {
        let mut rng = StdRng::seed_from_u64(49);
        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (3, 4);
        (game.wizards[1].x, game.wizards[1].y) = (6, 4);
        game.map.grid[4][4] = Tile::Water;
        let a = game.wizards[0].key.clone();
        let b = game.wizards[1].key.clone();
        hold_card(&mut game, Card::Spell(Spell::Freeze));
        game.cast_terrain(&a, 4, 4, Spell::Freeze).unwrap();
        game.step(&a, 4, 4).unwrap();
        game.end_by_player(&a).unwrap();
        hold_card(&mut game, Card::Spell(Spell::Fireball));
        game.cast_terrain(&b, 4, 4, Spell::Fireball).unwrap();
        assert_eq!(game.wizards[0].hp, MAX_HP - IGNITE_DAMAGE);
        assert!(!game.wizards[0].burning);
        assert_eq!(game.map.tile_at(4, 4), Some(Tile::Ice));
        game.end_by_player(&b).unwrap();
        game.step(&a, 3, 4).unwrap();
        assert_eq!(game.map.tile_at(4, 4), Some(Tile::Water));
        assert!(game.terrain.iter().all(|e| (e.x, e.y) != (4, 4)));
    }


    #[test]
    fn overlapping_fire_and_poison_explode_across_both_areas_in_either_order() {
        let mut rng = StdRng::seed_from_u64(44);
        for (first, second) in [(Spell::Fireball, Spell::Poison), (Spell::Poison, Spell::Fireball)] {
            let mut game = Game::default();
            game.start(&keys(4), &mut rng).unwrap();
            game.map = Map::new(MAP_SIZE, MAP_SIZE);
            for (wizard, (x, y)) in game.wizards.iter_mut().zip([(2, 4), (5, 6), (3, 4), (6, 4)]) {
                (wizard.x, wizard.y) = (x, y);
            }
            let a = game.wizards[0].key.clone();
            let b = game.wizards[1].key.clone();
            hold_card(&mut game, Card::Spell(first));
            game.cast_terrain(&a, 4, 4, first).unwrap();
            game.end_by_player(&a).unwrap();
            let (affected_tiles, reacts, _) = game.terrain_area(5, 4, second);
            assert!(reacts);
            assert!(affected_tiles.contains(&(3, 4)));
            assert!(affected_tiles.contains(&(6, 4)));
            let old_hp = game.wizards[2].hp;
            hold_card(&mut game, Card::Spell(second));
            game.cast_terrain(&b, 5, 4, second).unwrap();
            assert_eq!(game.state()["last"]["explosion"], true);
            assert_eq!(game.wizards[2].hp, old_hp - EXPLOSION_DAMAGE);
            assert_eq!(game.wizards[3].hp, MAX_HP - EXPLOSION_DAMAGE);
            assert!(game.wizards[2..].iter().all(|w| w.burning));
            assert_eq!(game.terrain.len(), affected_tiles.len());
            assert!(game.terrain.iter().all(|effect| effect.spell == Spell::Fireball && effect.expires == 5));
            for _ in 0..4 {
                let current = game.current().unwrap().to_owned();
                game.end_by_player(&current).unwrap();
            }
            assert!(game.terrain.is_empty());
            assert_eq!(game.wizards[3].hp, MAX_HP - EXPLOSION_DAMAGE - BURN_DAMAGE);
        }
    }


    #[test]
    fn terrain_cross_applies_contact_effect_to_enemy_occupied_arms() {
        let mut rng = StdRng::seed_from_u64(43);
        for spell in [Spell::Fireball, Spell::Poison] {
            let mut game = Game::default();
            game.start(&keys(3), &mut rng).unwrap();
            game.map = Map::new(MAP_SIZE, MAP_SIZE);
            (game.wizards[0].x, game.wizards[0].y) = (4, 3);
            (game.wizards[1].x, game.wizards[1].y) = (3, 4);
            (game.wizards[2].x, game.wizards[2].y) = (5, 4);
            let caster = game.wizards[0].key.clone();
            assert!(game.terrain_footprint(4, 4, spell).contains(&(3, 4)));
            assert!(game.terrain_footprint(4, 4, spell).contains(&(5, 4)));
            hold_card(&mut game, Card::Spell(spell));
            game.cast_terrain(&caster, 4, 4, spell).unwrap();
            assert_eq!(game.state()["last"]["affected"].as_array().unwrap().len(), 2);
            assert_eq!(game.wizards[0].hp, MAX_HP);
            for wizard in &game.wizards[1..] {
                if spell == Spell::Fireball {
                    assert_eq!(wizard.hp, MAX_HP - IGNITE_DAMAGE);
                    assert!(wizard.burning);
                } else {
                    assert_eq!(wizard.hp, MAX_HP - POISON_DAMAGE);
                    assert_eq!(wizard.poison_turns, 1);
                }
            }
        }
    }


    #[test]
    fn fire_spreads_in_a_cross_and_skips_water_and_the_caster() {
        let mut rng = StdRng::seed_from_u64(31);
        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (4, 3);
        (game.wizards[1].x, game.wizards[1].y) = (8, 8);
        let caster = game.wizards[0].key.clone();
        game.map.grid[4][5] = Tile::Water;
        hold_card(&mut game, Card::Spell(Spell::Fireball));
        game.cast_terrain(&caster, 4, 4, Spell::Fireball).unwrap();
        let tiles: std::collections::BTreeSet<_> = game.terrain.iter().map(|e| (e.x, e.y)).collect();
        assert_eq!(tiles, [(3, 4), (4, 4), (4, 5)].into_iter().collect());
    }


    #[test]
    fn fire_burns_once_next_turn_even_after_leaving_the_tile() {
        let mut rng = StdRng::seed_from_u64(40);
        let mut game = Game::default();
        game.start(&keys(2), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (4, 3);
        (game.wizards[1].x, game.wizards[1].y) = (3, 4);
        let a = game.wizards[0].key.clone();
        let b = game.wizards[1].key.clone();
        hold_card(&mut game, Card::Spell(Spell::Fireball));
        game.cast_terrain(&a, 4, 4, Spell::Fireball).unwrap();
        game.end_by_player(&a).unwrap();
        game.step(&b, 2, 4).unwrap();

        assert_eq!(game.wizards[1].hp, MAX_HP - IGNITE_DAMAGE - BURN_DAMAGE);
        assert!(!game.wizards[1].burning);
        game.end_by_player(&b).unwrap();
        game.end_by_player(&a).unwrap();
        assert_eq!(game.wizards[1].hp, MAX_HP - IGNITE_DAMAGE - BURN_DAMAGE);
        assert!(!game.wizards[1].burning);
        game.end_by_player(&b).unwrap();
        game.end_by_player(&a).unwrap();
        assert_eq!(game.wizards[1].hp, MAX_HP - IGNITE_DAMAGE - BURN_DAMAGE);
    }


    #[test]
    fn fire_damages_on_each_entry_and_interrupts_a_lethal_path() {
        let mut rng = StdRng::seed_from_u64(43);
        let mut game = Game::default();
        game.start(&keys(3), &mut rng).unwrap();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        let a = game.wizards[0].key.clone();
        let b = game.wizards[1].key.clone();
        let c = game.wizards[2].key.clone();
        (game.wizards[0].x, game.wizards[0].y) = (4, 3);
        (game.wizards[1].x, game.wizards[1].y) = (3, 4);
        (game.wizards[2].x, game.wizards[2].y) = (8, 8);
        hold_card(&mut game, Card::Spell(Spell::Fireball));
        game.cast_terrain(&a, 4, 4, Spell::Fireball).unwrap();
        game.end_by_player(&a).unwrap();
        game.step(&b, 4, 4).unwrap();
        assert_eq!(game.wizards[1].hp, MAX_HP - IGNITE_DAMAGE - 2 * BURN_DAMAGE);
        game.step(&b, 3, 4).unwrap();
        game.wizards[1].hp = BURN_DAMAGE;
        game.move_points = MOVE_POINTS;
        game.step(&b, 5, 4).unwrap();
        assert_eq!(game.wizards[1].hp, 0);
        assert_eq!(game.wizards[1].x, 4);
        assert_eq!(game.state()["last"]["path"], json!([[3, 4], [4, 4]]));
        assert_eq!(game.current(), Some(c.as_str()));
        game.end_by_player(&c).unwrap();
        assert!(!game.terrain.is_empty());
        game.end_by_player(&a).unwrap();
        assert!(!game.terrain.is_empty());
        game.end_by_player(&c).unwrap();
        assert!(game.terrain.is_empty());
    }

    #[test]
    fn routes_use_steps_and_cannot_cross_cliffs() {
        let mut map = Map::new(3, 2);
        map.elevations = vec![vec![0, 2, 2], vec![0, 1, 2]];
        assert!(!map.can_step((0, 0), (1, 0)));
        assert!(!map.can_step((1, 0), (0, 0)));
        let reachable = map.reachable(0, 0, 4, &|_, _| false, &|_, _| 1);
        assert_eq!(reachable.get(&(1, 0)), Some(&3));
        assert_eq!(reachable.get(&(1, 1)), Some(&2));
    }

    #[test]
    fn random_arena_seeds_are_reproducible_and_keep_the_board_connected() {
        let mut layouts = std::collections::HashSet::new();
        for seed in 0..64 {
            let map = Map::from_seed(seed);
            let repeat = Map::from_seed(seed);
            assert_eq!(map.grid, repeat.grid);
            assert_eq!(map.elevations, repeat.elevations);
            assert!(map.all_walkable_tiles_connected(), "seed {seed} in {}", map.name);
            assert!(SPAWNS.into_iter().all(|(x, y)| map.walkable(x, y)));
            layouts.insert((map.to_json(), map.elevations));
        }
        assert!(layouts.len() > 48);
    }

    #[test]
    fn randomized_rivers_have_three_walkable_bridges() {
        for seed in 0..64 {
            let map = Map::from_seed(seed);
            if map.name != "River Crossing" { continue; }
            let bridges: Vec<_> = map.grid.iter().enumerate().flat_map(|(y, row)| {
                row.iter().enumerate().filter_map(move |(x, tile)| (*tile == Tile::Bridge).then_some((x as i32, y as i32)))
            }).collect();
            assert_eq!(bridges.len(), 3);
            assert!(bridges.into_iter().all(|(x, y)| map.walkable(x, y)));
        }
    }

    #[test]
    fn compact_arenas_connect_all_spawns() {
        for index in 0..4 {
            let map = Map::arena(index);
            for (x, y) in SPAWNS {
                let reachable = map.reachable(x, y, 20, &|_, _| false, &|_, _| 1);
                for (other_x, other_y) in SPAWNS {
                    if (other_x, other_y) != (x, y) {
                        assert!(reachable.contains_key(&(other_x, other_y)), "arena {index}: spawn ({x}, {y}) cannot reach ({other_x}, {other_y})");
                    }
                }
            }
        }
    }

    #[test]
    fn arcane_blade_requires_orthogonal_adjacency_and_uses_accuracy_bonus() {
        let rng = &mut StdRng::seed_from_u64(29);
        let mut game = Game::default();
        game.start(&keys(2), rng).unwrap();
        let caster = game.wizards[0].key.clone();
        let target = game.wizards[1].key.clone();
        (game.wizards[0].x, game.wizards[0].y) = (3, 3);
        (game.wizards[1].x, game.wizards[1].y) = (4, 4);

        let spell = Spell::parse("arcane_blade").unwrap();
        assert_eq!(spell.hit_chance(0, 0), 80);
        assert_eq!(spell.hit_chance(1, 0), 81);
        assert_eq!(spell.hit_chance(50, 0), 95);
        assert_eq!(game.targets()[0]["arcane_blade"], "out of range");
        assert!(game.attack(&caster, &target, spell, rng).is_err());
        assert!(game.cast_terrain(&caster, 2, 3, spell).is_err());
        assert!(!game.attack_used);

        game.wizards[1].y = 3;
        assert_eq!(game.targets()[0]["arcane_blade"], Value::Null);
        hold_card(&mut game, Card::Spell(spell));
        game.attack(&caster, &target, spell, rng).unwrap();
        assert!(game.attack_used);
        assert_eq!(game.last.as_ref().unwrap()["spell"], "arcane_blade");
        assert_eq!(game.wizards[0].accuracy_bonus, 1);
        assert_eq!(spell.hit_chance(game.wizards[0].accuracy_bonus, 0), 81);
    }

    #[test]
    fn spell_range_cover_and_freeze_turn_penalty() {
        let rng = &mut StdRng::seed_from_u64(29);
        let mut g = Game::default();
        g.start(&keys(2), rng).unwrap();
        g.map = Map::arena(0);
        let first = g.wizards[0].key.clone();
        let second = g.wizards[1].key.clone();

        (g.wizards[0].x, g.wizards[0].y) = (3, 3);
        (g.wizards[1].x, g.wizards[1].y) = (5, 3);
        assert_eq!(g.attack(&first, &second, Spell::Fireball, rng), Err("blocked by cover".into()));
        assert!(!g.attack_used);
        assert!(!Map::arena(1).clear_shot((3, 2), (7, 2), |_, _| false));
        assert!(Map::arena(1).clear_shot((3, 4), (7, 4), |_, _| false));

        (g.wizards[0].x, g.wizards[0].y) = (2, 5);
        (g.wizards[1].x, g.wizards[1].y) = (6, 5);
        assert_eq!(g.targets()[0]["fireball"], Value::Null);
        assert_eq!(g.targets()[0]["freeze"], "out of range");
        g.wizards[1].x = 7;
        assert_eq!(g.targets()[0]["fireball"], "out of range");
        g.wizards[1].x = 4;
        for _ in 0..20 {
            hold_card(&mut g, Card::Spell(Spell::Freeze));
            g.attack(&first, &second, Spell::Freeze, rng).unwrap();
            if g.wizards[1].chill_penalty > 0 {
                break;
            }
            g.end_by_player(&first).unwrap();
            assert_eq!(g.move_points, MOVE_POINTS);
            g.end_by_player(&second).unwrap();
        }
        assert_eq!(g.wizards[1].chill_penalty, 1);
        g.end_by_player(&first).unwrap();
        assert_eq!(g.move_points, MOVE_POINTS - 1);
        assert_eq!(g.wizards[1].chill_penalty, 0);
        g.end_by_player(&second).unwrap();
        g.end_by_player(&first).unwrap();
        assert_eq!(g.move_points, MOVE_POINTS);
    }

    #[test]
    fn the_last_wizard_standing_wins() {
        let rng = &mut StdRng::seed_from_u64(17);
        let mut g = Game::default();
        g.start(&keys(3), rng).unwrap();
        let order: Vec<String> = g.wizards.iter().map(|w| w.key.clone()).collect();
        for i in 0..g.wizards.len() {
            g.wizards[i].x = 3;
            g.wizards[i].y = 3 + (i as i32) + 1;
        }
        g.wizards[2].hp = 0;
        while g.phase == Phase::Playing {
            let me = g.current().unwrap().to_string();
            let foe = order
                .iter()
                .find(|k| **k != me && g.wizards.iter().any(|w| &w.key == *k && w.hp > 0))
                .unwrap()
                .clone();
            let mi = g.wizards.iter().position(|w| w.key == me).unwrap();
            let fi = g.wizards.iter().position(|w| w.key == foe).unwrap();
            g.wizards[fi].x = g.wizards[mi].x + 1;
            g.wizards[fi].y = g.wizards[mi].y;
            hold_card(&mut g, Card::Spell(Spell::Fireball));
            g.attack(&me, &foe, Spell::Fireball, rng).unwrap();
            if g.phase == Phase::Playing {
                g.end_by_player(&me).unwrap();
            }
        }
        let standing: Vec<_> = g.wizards.iter().filter(|w| w.hp > 0).collect();
        assert_eq!(standing.len(), 1);
        assert_eq!(g.state()["winner"], json!(standing[0].key));
    }

    #[test]
    fn each_cast_raises_accuracy_by_one_point() {
        let rng = &mut StdRng::seed_from_u64(23);
        let mut g = Game::default();
        g.start(&keys(2), rng).unwrap();
        let (first, second) = (g.wizards[0].key.clone(), g.wizards[1].key.clone());
        (g.wizards[0].x, g.wizards[0].y) = (3, 3);
        (g.wizards[1].x, g.wizards[1].y) = (5, 3);
        assert_eq!(g.wizards[0].accuracy_bonus, 0);
        hold_card(&mut g, Card::Spell(Spell::Freeze));
        g.attack(&first, &second, Spell::Freeze, rng).unwrap();
        assert_eq!(g.wizards[0].accuracy_bonus, 1);
        assert_eq!(g.state()["wizards"][0]["accuracy_bonus"], json!(1));
        g.end_by_player(&first).unwrap();
        g.end_by_player(&second).unwrap();
        hold_card(&mut g, Card::Spell(Spell::Freeze));
        g.attack(&first, &second, Spell::Freeze, rng).unwrap();
        assert_eq!(g.wizards[0].accuracy_bonus, 2);
    }

    #[test]
    fn turn_deadline_does_not_extend_after_actions() {
        let mut rng = StdRng::seed_from_u64(33);
        let mut g = Game::default();
        g.start(&keys(2), &mut rng).unwrap();
        let player = g.current().unwrap().to_owned();
        let deadline = g.turn_deadline;
        let remaining = g.state()["turn_remaining_ms"].as_u64().unwrap();
        assert!((29_000..=30_000).contains(&remaining));
        hold_card(&mut g, Card::Shield);
        g.shield(&player).unwrap();
        assert_eq!(g.turn_deadline, deadline);
        assert!(!g.expire_turn(deadline - Duration::from_millis(1)));
        assert!(g.expire_turn(deadline));
        assert_ne!(g.current(), Some(player.as_str()));
        assert_eq!(g.state()["log"].as_array().unwrap().last().unwrap()["k"], "skip");
        assert!((29_000..=30_000).contains(&g.state()["turn_remaining_ms"].as_u64().unwrap()));
    }

    #[test]
    fn two_vs_two_requires_four_and_ends_when_one_team_remains() {
        let mut rng = StdRng::seed_from_u64(19);
        assert!(Game::default().start_mode(&keys(3), true, &mut rng).is_err());
        let players = keys(4);
        let mut game = Game::default();
        game.start_mode(&players, true, &mut rng).unwrap();
        for (seat, player) in players.iter().enumerate() {
            let wizard = game.wizards.iter().find(|w| w.key == *player).unwrap();
            assert_eq!(wizard.team, Some((seat / 2 + 1) as u8));
        }
        let active = game.wizards[0].key.clone();
        let team = game.wizards[0].team;
        let ally = game.wizards.iter().position(|w| w.team == team && w.key != active).unwrap();
        let ally_key = game.wizards[ally].key.clone();
        game.map = Map::new(MAP_SIZE, MAP_SIZE);
        (game.wizards[0].x, game.wizards[0].y) = (4, 4);
        (game.wizards[ally].x, game.wizards[ally].y) = (5, 4);
        assert_eq!(game.attack(&active, &ally_key, Spell::ArcaneBlade, &mut rng), Err("that wizard is your ally".into()));
        hold_card(&mut game, Card::Spell(Spell::Poison));
        game.cast_terrain(&active, 5, 4, Spell::Poison).unwrap();
        assert_eq!(game.wizards[ally].hp, MAX_HP);
        assert_eq!(game.wizards[ally].poison_turns, 0);
        let enemies: Vec<_> = game.wizards.iter().filter(|w| w.team != team).map(|w| w.key.clone()).collect();
        for enemy in enemies { game.forfeit(&enemy); }
        assert_eq!(game.phase, Phase::Over);
        assert_eq!(game.state()["winner_team"], team.unwrap());
        assert_eq!(game.wizards.iter().filter(|w| w.hp > 0).count(), 2);
    }

    #[test]
    fn active_players_forfeit_ends_a_duel_immediately() {
        let mut game = Game::default();
        game.start(&keys(2), &mut StdRng::seed_from_u64(19)).unwrap();
        let active = game.wizards[0].key.clone();
        let survivor = game.wizards[1].key.clone();
        assert!(game.log.iter().any(|entry| entry["k"] == "init" && entry["who"] == active));
        game.forfeit(&active);
        assert_eq!(game.phase, Phase::Over);
        assert_eq!(game.state()["winner"], survivor);
        assert_eq!(game.current(), None);
    }

    #[test]
    fn leaving_or_stalling_moves_the_game_on() {
        let rng = &mut StdRng::seed_from_u64(19);
        let mut g = Game::default();
        g.start(&keys(3), rng).unwrap();
        let order: Vec<String> = g.wizards.iter().map(|w| w.key.clone()).collect();
        assert!(g.expire_turn(g.turn_deadline));
        assert_eq!(g.current(), Some(order[1].as_str()));
        g.forfeit(&order[1]);
        assert_eq!(g.current(), Some(order[2].as_str()));
        g.forfeit(&order[0]);
        assert_eq!(g.phase, Phase::Over);
        assert_eq!(g.state()["winner"], json!(order[2]));
    }
}
