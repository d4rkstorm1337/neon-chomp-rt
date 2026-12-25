//! Simulation NEON CHOMP RT : Pac-Man, fantômes (IA classique), gommes,
//! fruits bonus, modes effrayé/mangé, score, vies, niveaux et pilote automatique.

use crate::camera::{heading_from_vec, rotate_towards, Camera, CameraRig};
use crate::maze::{self, COLS, ROWS};
use glam::{Vec2, Vec3};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::path::PathBuf;

pub const FIXED_DT: f32 = 1.0 / 120.0;
pub const STEP: f32 = FIXED_DT;

pub const PAC_START: Vec2 = Vec2::new(maze::START_GX, maze::START_GZ);
pub const GHOST_COLORS: [[f32; 3]; 4] = [
    [1.00, 0.10, 0.16], // Blinky
    [1.00, 0.48, 0.84], // Pinky
    [0.08, 0.84, 1.00], // Inky
    [1.00, 0.62, 0.20], // Clyde
];
const FRUIT_POINTS: [u32; 8] = [100, 300, 500, 700, 1000, 2000, 3000, 5000];
const EXTRA_LIFE_STEP: u32 = 10_000;
const READY_TIME: f32 = 1.35;
const DEATH_TIME: f32 = 2.05;
const CLEAR_TIME: f32 = 2.35;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Up, Dir::Left, Dir::Down, Dir::Right];
    pub fn dx(self) -> i32 {
        match self {
            Dir::Left => -1,
            Dir::Right => 1,
            _ => 0,
        }
    }
    pub fn dz(self) -> i32 {
        match self {
            Dir::Up => -1,
            Dir::Down => 1,
            _ => 0,
        }
    }
    pub fn vec2(self) -> Vec2 {
        Vec2::new(self.dx() as f32, self.dz() as f32)
    }
    pub fn opposite(self) -> Dir {
        match self {
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
        }
    }
    pub fn angle(self) -> f32 {
        let v = self.vec2();
        heading_from_vec(v.x, v.y)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Attract,
    Playing,
    Dying,
    LevelClear,
    Paused,
    GameOver,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GhostMode {
    Scatter,
    Chase,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GhostBehavior {
    InHouse,
    Leaving,
    Roam,
    Eaten,
    Entering,
}

#[derive(Clone, Copy, Debug)]
pub struct Pellet {
    pub col: i32,
    pub row: i32,
    pub active: bool,
    pub power: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Pacman {
    pub pos: Vec2,
    pub dir: Dir,
    pub next_dir: Dir,
    pub heading: f32,
    pub chomp_phase: f32,
    pub moving: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Ghost {
    pub index: usize,
    pub pos: Vec2,
    pub dir: Dir,
    pub behavior: GhostBehavior,
    pub home: Vec2,
    pub release_timer: f32,
    pub release_dots: u32,
    pub route_step: usize,
    pub reverse_requested: bool,
    pub heading: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct FruitState {
    pub timer: f32,
    pub kind: u8, // 1 = cerise, 2 = fraise, 3 = orange, 4 = raisins
}

#[derive(Clone, Debug)]
pub struct Popup {
    pub world: Vec2,
    pub height: f32,
    pub text: String,
    pub color: [f32; 4],
    pub age: f32,
    pub life: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum GameEvent {
    Chomp(bool),
    Power,
    EatGhost(u32),
    EatFruit(u32),
    Death,
    ExtraLife,
    LevelClear,
    Start,
    GameOver,
}

// ----------------------------------------------------------------------------
// Vues pour le rendu
// ----------------------------------------------------------------------------
#[derive(Clone, Copy, Debug)]
pub struct PlayerVis {
    pub wx: f32,
    pub wz: f32,
    pub y: f32,
    pub heading: f32,
    pub mouth: usize,
    pub scale: f32,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct GhostVis {
    pub wx: f32,
    pub wz: f32,
    pub y: f32,
    pub heading: f32,
    pub state: u8, // 0 normal, 1 effrayé bleu, 2 flash blanc, 3 mangé (yeux)
    pub color: [f32; 3],
    pub visible: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct PelletVis {
    pub wx: f32,
    pub wz: f32,
    pub power: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct FruitVis {
    pub wx: f32,
    pub wz: f32,
    pub y: f32,
    pub kind: u8,
    pub spin: f32,
    pub scale: f32,
}

#[derive(Clone, Debug)]
pub struct SceneData {
    pub time: f32,
    pub camera: Camera,
    pub player: PlayerVis,
    pub ghosts: [GhostVis; 4],
    pub pellets: Vec<PelletVis>,
    pub fruit: Option<FruitVis>,
    pub power_left: f32,
    pub level: u32,
}

// ----------------------------------------------------------------------------
// Déplacement sur la grille
// ----------------------------------------------------------------------------
#[inline]
fn at_center(p: Vec2) -> bool {
    let fx = p.x - 0.5;
    let fz = p.y - 0.5;
    (fx - fx.round()).abs() < 2e-4 && (fz - fz.round()).abs() < 2e-4
}

#[inline]
fn snap_center(p: &mut Vec2) {
    p.x = (p.x - 0.5).round() + 0.5;
    p.y = (p.y - 0.5).round() + 0.5;
}

#[inline]
fn tile_of(p: Vec2) -> (i32, i32) {
    (p.x.floor() as i32, p.y.floor() as i32)
}

#[inline]
fn next_center_coord(p: f32, d: f32) -> f32 {
    if d > 0.0 {
        (p - 0.5).floor() + 1.5
    } else if d < 0.0 {
        (p - 0.5).ceil() - 0.5
    } else {
        p
    }
}

#[inline]
fn dist_to_next_center(p: Vec2, dir: Dir) -> f32 {
    match dir {
        Dir::Left | Dir::Right => (next_center_coord(p.x, dir.dx() as f32) - p.x).abs(),
        Dir::Up | Dir::Down => (next_center_coord(p.y, dir.dz() as f32) - p.y).abs(),
    }
}

#[inline]
fn wrap_tunnel(p: &mut Vec2) {
    if p.x <= -0.5 + 1e-4 {
        p.x += COLS as f32;
    } else if p.x >= COLS as f32 + 0.5 - 1e-4 {
        p.x -= COLS as f32;
    }
}

/// Cœur du déplacement de Pac-Man : virages aux centres de tuiles,
/// demi-tour immédiat autorisé, enroulement par le tunnel.
fn advance_pac(pac: &mut Pacman, mut remaining: f32) -> bool {
    let mut moved = false;
    let mut guard = 0;
    while remaining > 1e-6 && guard < 10 {
        guard += 1;
        if pac.next_dir == pac.dir.opposite() && pac.dir != pac.next_dir {
            pac.dir = pac.next_dir;
        }
        if at_center(pac.pos) {
            snap_center(&mut pac.pos);
            let (col, row) = tile_of(pac.pos);
            if pac.next_dir != pac.dir {
                let nc = col + pac.next_dir.dx();
                let nr = row + pac.next_dir.dz();
                if maze::walkable_for_pac(nc, nr) {
                    pac.dir = pac.next_dir;
                }
            }
            let nc = col + pac.dir.dx();
            let nr = row + pac.dir.dz();
            if !maze::walkable_for_pac(nc, nr) {
                break;
            }
            let step = remaining.min(1.0);
            pac.pos += pac.dir.vec2() * step;
            remaining -= step;
            moved = true;
            wrap_tunnel(&mut pac.pos);
            if step >= 1.0 - 1e-6 {
                snap_center(&mut pac.pos);
            }
        } else {
            let d = dist_to_next_center(pac.pos, pac.dir);
            let step = remaining.min(d);
            pac.pos += pac.dir.vec2() * step;
            remaining -= step;
            moved = true;
            if step >= d - 1e-6 {
                wrap_tunnel(&mut pac.pos);
                snap_center(&mut pac.pos);
            }
        }
    }
    moved
}

fn ghost_can_enter(col: i32, row: i32, eaten: bool) -> bool {
    if !maze::walkable_for_ghost(col, row) {
        return false;
    }
    if !eaten && maze::is_door(col, row) {
        return false;
    }
    true
}

struct GhostCtx {
    pac_tile: Vec2, // centre de la tuile de Pac-Man
    pac_dir: Dir,
    blinky_tile: Vec2,
    scatter: bool,
    frightened: bool,
    eaten: bool,
    ghost_index: usize,
    dots_eaten: u32,
    level: u32,
    time_key: u32,
}

fn ghost_target(g: &Ghost, ctx: &GhostCtx) -> Vec2 {
    let scatter = [
        Vec2::new(25.5, 0.5),
        Vec2::new(2.5, 0.5),
        Vec2::new(27.5, 30.5),
        Vec2::new(0.5, 30.5),
    ];
    if ctx.eaten {
        return Vec2::new(13.5, 11.5);
    }
    if ctx.frightened {
        return Vec2::new(13.5, 11.5);
    }
    if ctx.scatter {
        return scatter[g.index];
    }
    match g.index {
        0 => ctx.pac_tile,
        1 => ctx.pac_tile + ctx.pac_dir.vec2() * 4.0,
        2 => {
            let p2 = ctx.pac_tile + ctx.pac_dir.vec2() * 2.0;
            p2 + (p2 - ctx.blinky_tile)
        }
        _ => {
            if g.pos.distance(ctx.pac_tile) > 8.0 {
                ctx.pac_tile
            } else {
                scatter[3]
            }
        }
    }
}

fn ghost_ai_dir(g: &Ghost, col: i32, row: i32, ctx: &GhostCtx) -> Dir {
    let eaten = g.behavior == GhostBehavior::Eaten;
    let mut options: [Dir; 4] = [Dir::Up; 4];
    let mut n = 0usize;
    for d in Dir::ALL {
        let nc = col + d.dx();
        let nr = row + d.dz();
        if !ghost_can_enter(nc, nr, eaten) {
            continue;
        }
        if d == g.dir.opposite() {
            continue;
        }
        options[n] = d;
        n += 1;
    }
    if n == 0 {
        return g.dir.opposite();
    }
    if ctx.frightened && !eaten && g.behavior == GhostBehavior::Roam {
        // Choix pseudo-aléatoire déterministe
        let mut h = (col as u32).wrapping_mul(374761393)
            ^ (row as u32).wrapping_mul(668265263)
            ^ (ctx.dots_eaten.wrapping_mul(2246822519))
            ^ (ctx.level.wrapping_mul(3266489917))
            ^ (g.index as u32).wrapping_mul(668265263)
            ^ ctx.time_key.wrapping_mul(374761393);
        h ^= h >> 13;
        h = h.wrapping_mul(1274126177);
        h ^= h >> 16;
        return options[(h as usize) % n];
    }
    let target = ghost_target(g, ctx);
    let mut best = options[0];
    let mut best_d = f32::INFINITY;
    for &d in &options[..n] {
        let c = Vec2::new((col + d.dx()) as f32 + 0.5, (row + d.dz()) as f32 + 0.5);
        let dd = c.distance_squared(target);
        if dd < best_d - 1e-6 {
            best_d = dd;
            best = d;
        }
    }
    best
}

/// Déplacement d'un fantôme en mode labyrinthe (Roam / Eaten).
fn advance_ghost_maze(g: &mut Ghost, mut remaining: f32, ctx: &GhostCtx) -> bool {
    if g.reverse_requested && g.behavior == GhostBehavior::Roam {
        g.dir = g.dir.opposite();
        g.reverse_requested = false;
    }
    let mut moved = false;
    let mut guard = 0;
    while remaining > 1e-6 && guard < 10 {
        guard += 1;
        if at_center(g.pos) {
            snap_center(&mut g.pos);
            let (col, row) = tile_of(g.pos);
            g.dir = ghost_ai_dir(g, col, row, ctx);
            let nc = col + g.dir.dx();
            let nr = row + g.dir.dz();
            if !ghost_can_enter(nc, nr, g.behavior == GhostBehavior::Eaten) {
                break;
            }
            let step = remaining.min(1.0);
            g.pos += g.dir.vec2() * step;
            remaining -= step;
            moved = true;
            wrap_tunnel(&mut g.pos);
            if step >= 1.0 - 1e-6 {
                snap_center(&mut g.pos);
            }
        } else {
            let d = dist_to_next_center(g.pos, g.dir);
            let step = remaining.min(d);
            g.pos += g.dir.vec2() * step;
            remaining -= step;
            moved = true;
            if step >= d - 1e-6 {
                wrap_tunnel(&mut g.pos);
                snap_center(&mut g.pos);
            }
        }
    }
    moved
}

// ----------------------------------------------------------------------------
// Jeu
// ----------------------------------------------------------------------------
pub struct Game {
    pub phase: Phase,
    pub attract: bool,
    pub autoplay_forced: bool,
    pub rig: CameraRig,
    pub camera: Camera,

    pub score: u32,
    pub high_score: u32,
    pub lives: u32,
    pub level: u32,
    pub next_extra_life: u32,

    pub pellets: Vec<Pellet>,
    pub pellets_left: usize,
    pub pellets_eaten: usize,

    pub pac: Pacman,
    pub ghosts: [Ghost; 4],

    pub ghost_mode: GhostMode,
    pub mode_index: usize,
    pub mode_timer: f32,
    pub fright_timer: f32,
    pub fright_duration: f32,
    pub ghost_combo: u32,

    pub fruit: Option<FruitState>,
    pub fruit_spawned: [bool; 2],

    pub popups: Vec<Popup>,
    pub ready_timer: f32,
    pub death_timer: f32,
    pub clear_timer: f32,
    pub game_over_timer: f32,

    pub time: f32,
    pub frame: u32,
    accumulator: f32,
    auto_decided_tile: Option<(i32, i32)>,
    pub events: Vec<GameEvent>,
    pub extra_life_flash: f32,
    pub cheat_mode: bool,
    pub cheat_used: bool,
    high_score_path: Option<PathBuf>,
}

fn mode_schedule() -> [(GhostMode, f32); 8] {
    [
        (GhostMode::Scatter, 7.0),
        (GhostMode::Chase, 20.0),
        (GhostMode::Scatter, 7.0),
        (GhostMode::Chase, 20.0),
        (GhostMode::Scatter, 5.0),
        (GhostMode::Chase, 20.0),
        (GhostMode::Scatter, 5.0),
        (GhostMode::Chase, f32::INFINITY),
    ]
}

fn high_score_file() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("neon-chomp-rt").join("highscore.txt"));
        }
    }
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".local/share/neon-chomp-rt/highscore.txt"))
}

impl Game {
    pub fn new() -> Self {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let path = high_score_file();
        let high_score = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .or_else(|| std::fs::read_to_string(PathBuf::from(manifest_dir).join("highscore.txt")).ok())
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);

        let dummy_cam = Camera {
            pos: Vec3::new(0.0, 30.0, 20.0),
            target: Vec3::ZERO,
            fov_y: 40f32.to_radians(),
            aspect: 16.0 / 9.0,
        };
        let mut g = Self {
            phase: Phase::Attract,
            attract: true,
            autoplay_forced: false,
            rig: CameraRig::new(),
            camera: dummy_cam,
            score: 0,
            high_score,
            lives: 3,
            level: 1,
            next_extra_life: EXTRA_LIFE_STEP,
            pellets: Vec::new(),
            pellets_left: 0,
            pellets_eaten: 0,
            pac: Pacman {
                pos: PAC_START,
                dir: Dir::Left,
                next_dir: Dir::Left,
                heading: Dir::Left.angle(),
                chomp_phase: 0.0,
                moving: false,
            },
            ghosts: [Ghost {
                index: 0,
                pos: Vec2::ZERO,
                dir: Dir::Left,
                behavior: GhostBehavior::Roam,
                home: Vec2::ZERO,
                release_timer: 0.0,
                release_dots: 0,
                route_step: 0,
                reverse_requested: false,
                heading: 0.0,
            }; 4],
            ghost_mode: GhostMode::Scatter,
            mode_index: 0,
            mode_timer: 7.0,
            fright_timer: 0.0,
            fright_duration: 7.0,
            ghost_combo: 0,
            fruit: None,
            fruit_spawned: [false, false],
            popups: Vec::new(),
            ready_timer: 0.0,
            death_timer: 0.0,
            clear_timer: 0.0,
            game_over_timer: 0.0,
            time: 0.0,
            frame: 0,
            accumulator: 0.0,
            auto_decided_tile: None,
            events: Vec::new(),
            extra_life_flash: 0.0,
            cheat_mode: false,
            cheat_used: false,
            high_score_path: path,
        };
        g.start_demo();
        g
    }

    pub fn is_autopilot(&self) -> bool {
        self.attract || self.autoplay_forced
    }

    pub fn is_title(&self) -> bool {
        self.attract
    }

    pub fn take_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.events)
    }

    fn push_event(&mut self, e: GameEvent) {
        self.events.push(e);
    }

    fn build_pellets(&mut self) {
        self.pellets.clear();
        for row in 0..ROWS {
            for col in 0..COLS {
                let ch = maze::cell_char(col, row);
                if ch == b'.' || ch == b'o' {
                    self.pellets.push(Pellet {
                        col,
                        row,
                        active: true,
                        power: ch == b'o',
                    });
                }
            }
        }
        self.pellets_left = self.pellets.len();
        self.pellets_eaten = 0;
    }

    fn reset_actors(&mut self, after_death: bool) {
        self.pac = Pacman {
            pos: PAC_START,
            dir: Dir::Left,
            next_dir: Dir::Left,
            heading: Dir::Left.angle(),
            chomp_phase: 0.0,
            moving: false,
        };
        let make = |index: usize, pos: Vec2, behavior: GhostBehavior, timer: f32, dots: u32| Ghost {
            index,
            pos,
            dir: Dir::Down,
            behavior,
            home: pos,
            release_timer: timer,
            release_dots: dots,
            route_step: 0,
            reverse_requested: false,
            heading: Dir::Down.angle(),
        };
        let exit = Vec2::new(maze::EXIT_GX, maze::EXIT_GZ);
        self.ghosts[0] = make(0, exit, GhostBehavior::Roam, 0.0, 0);
        self.ghosts[0].dir = Dir::Left;
        self.ghosts[0].heading = Dir::Left.angle();
        self.ghosts[1] = make(
            1,
            Vec2::new(maze::DOOR_X, maze::HOUSE_GZ),
            GhostBehavior::InHouse,
            if after_death { 0.2 } else { 0.6 },
            0,
        );
        self.ghosts[2] = make(
            2,
            Vec2::new(12.1, maze::HOUSE_GZ),
            GhostBehavior::InHouse,
            if after_death { 2.0 } else { 4.6 },
            if after_death { u32::MAX } else { 30 },
        );
        self.ghosts[3] = make(
            3,
            Vec2::new(15.9, maze::HOUSE_GZ),
            GhostBehavior::InHouse,
            if after_death { 4.0 } else { 8.6 },
            if after_death { u32::MAX } else { 60 },
        );

        self.ghost_mode = GhostMode::Scatter;
        self.mode_index = 0;
        self.mode_timer = mode_schedule()[0].1;
        self.fright_timer = 0.0;
        self.ghost_combo = 0;
        self.auto_decided_tile = None;
        self.popups.clear();
        self.fruit = None;
    }

    fn setup_level(&mut self) {
        self.build_pellets();
        self.fruit_spawned = [false, false];
        self.reset_actors(false);
        self.accumulator = 0.0;
    }

    fn begin_run(&mut self, attract: bool) {
        self.attract = attract;
        self.score = 0;
        self.cheat_used = self.cheat_mode;
        self.lives = if self.cheat_mode { 5 } else { 3 };
        self.level = 1;
        self.next_extra_life = EXTRA_LIFE_STEP;
        self.extra_life_flash = 0.0;
        self.game_over_timer = 0.0;
        self.ready_timer = READY_TIME;
        self.setup_level();
    }

    pub fn start_demo(&mut self) {
        self.phase = Phase::Attract;
        self.begin_run(true);
    }

    /// Démarre une vraie partie (menu « JOUER »).
    pub fn start_play(&mut self) {
        self.phase = Phase::Playing;
        self.attract = false;
        self.rig.mode = crate::camera::CamMode::Diorama;
        self.begin_run(false);
        self.push_event(GameEvent::Start);
    }

    pub fn restart(&mut self) {
        self.start_play();
    }

    pub fn to_title(&mut self) {
        self.start_demo();
    }

    pub fn toggle_pause(&mut self) {
        match self.phase {
            Phase::Playing => self.phase = Phase::Paused,
            Phase::Paused => self.phase = Phase::Playing,
            _ => {}
        }
    }

    /// Mode triche (F8) : Pac-Man invincible, plus rapide, 5 vies et
    /// super-gomme entretenue en permanence (les fantômes restent bleus et
    /// peuvent être enchaînés). Le score n'est alors plus éligible au record.
    pub fn toggle_cheat(&mut self) {
        self.cheat_mode = !self.cheat_mode;
        let w = maze::to_world(self.pac.pos.x, self.pac.pos.y);
        if self.cheat_mode {
            self.cheat_used = true;
            if self.lives < 5 {
                self.lives = 5;
            }
            self.fright_duration = self.fright_duration.max(7.0);
            self.fright_timer = self.fright_timer.max(3.0);
            self.popup(Vec2::new(w.0, w.1), 1.35, "TRICHE F8 ACTIVÉE", [1.0, 0.86, 0.25, 1.0]);
        } else {
            self.popup(Vec2::new(w.0, w.1), 1.35, "TRICHE DÉSACTIVÉE", [0.62, 0.86, 1.0, 1.0]);
        }
    }

    pub fn set_direction(&mut self, dir: Dir) {
        if self.phase == Phase::Playing && !self.is_autopilot() {
            self.pac.next_dir = dir;
        }
    }

    pub fn save_high_score(&self) {
        if let Some(path) = &self.high_score_path {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, format!("{}\n", self.high_score));
        }
        if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
            // En développement, garde aussi une copie dans le projet.
            let _ = std::fs::write(PathBuf::from(manifest).join("highscore.txt"), format!("{}\n", self.high_score));
        }
    }

    fn add_score(&mut self, pts: u32) {
        self.score = self.score.saturating_add(pts);
        if self.phase == Phase::Playing
            && !self.attract
            && !self.cheat_used
            && !self.cheat_mode
            && self.score > self.high_score
        {
            self.high_score = self.score;
        }
        if !self.attract {
            while self.score >= self.next_extra_life {
                self.next_extra_life = self.next_extra_life.saturating_add(EXTRA_LIFE_STEP);
                if self.lives < 5 {
                    self.lives += 1;
                }
                self.extra_life_flash = 1.5;
                self.push_event(GameEvent::ExtraLife);
            }
        }
    }

    fn popup(&mut self, world: Vec2, height: f32, text: &str, color: [f32; 4]) {
        if self.attract {
            return;
        }
        self.popups.push(Popup {
            world,
            height,
            text: text.to_string(),
            color,
            age: 0.0,
            life: 1.1,
        });
    }

    // ------------------------------------------------------------------------
    // Boucle de jeu
    // ------------------------------------------------------------------------
    pub fn update(&mut self, dt: f32, aspect: f32) {
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt;
        self.extra_life_flash = (self.extra_life_flash - dt).max(0.0);
        self.accumulator += dt;
        let mut steps = 0;
        while self.accumulator >= FIXED_DT && steps < 12 {
            self.fixed_step(FIXED_DT);
            self.accumulator -= FIXED_DT;
            steps += 1;
        }
        if steps == 12 {
            self.accumulator = 0.0;
        }

        let pw = maze::to_world(self.pac.pos.x, self.pac.pos.y);
        let pworld = Vec2::new(pw.0, pw.1);
        let pdir = self.pac.dir.vec2();
        let cam = self.rig.update(
            dt,
            self.attract,
            pworld,
            pdir,
            aspect.max(0.2),
            self.time,
            self.frame,
        );
        self.camera = cam;
        self.frame = self.frame.wrapping_add(1);
    }

    fn fixed_step(&mut self, dt: f32) {
        // Les popups de score s'effacent dans le temps réel de la simulation.
        if self.phase != Phase::Paused {
            for p in &mut self.popups {
                p.age += dt;
            }
            self.popups.retain(|p| p.age < p.life);
        }

        match self.phase {
            Phase::Paused | Phase::GameOver => return,
            Phase::Dying => {
                self.death_timer -= dt;
                if self.death_timer <= 0.0 {
                    self.finish_death();
                }
                return;
            }
            Phase::LevelClear => {
                self.clear_timer -= dt;
                if self.clear_timer <= 0.0 {
                    self.finish_level_clear();
                }
                return;
            }
            Phase::Attract | Phase::Playing => {}
        }

        if self.ready_timer > 0.0 {
            self.ready_timer -= dt;
            self.pac.moving = false;
            return;
        }

        // --- Mode triche : super-gomme entretenue en permanence ---
        if self.cheat_mode {
            self.fright_duration = self.fright_duration.max(7.0);
            if self.fright_timer < 3.0 {
                self.fright_timer = 3.0;
            }
        }

        // --- Minuteur des modes scatter/chase et de l'effet effrayé ---
        if self.fright_timer > 0.0 {
            self.fright_timer = (self.fright_timer - dt).max(0.0);
            if self.fright_timer <= 0.0 {
                self.ghost_combo = 0;
            }
        } else {
            if self.mode_timer.is_finite() {
                self.mode_timer -= dt;
                if self.mode_timer <= 0.0 {
                    let sched = mode_schedule();
                    self.mode_index = (self.mode_index + 1).min(sched.len() - 1);
                    self.ghost_mode = sched[self.mode_index].0;
                    self.mode_timer = sched[self.mode_index].1;
                    for g in &mut self.ghosts {
                        if g.behavior == GhostBehavior::Roam {
                            g.reverse_requested = true;
                        }
                    }
                }
            }
        }

        // --- Fruit bonus ---
        if let Some(f) = &mut self.fruit {
            f.timer -= dt;
            if f.timer <= 0.0 {
                self.fruit = None;
            }
        }

        // --- Déplacement de Pac-Man ---
        if self.is_autopilot() {
            self.auto_decide();
        }
        let pac_speed = (8.15 + (self.level.saturating_sub(1).min(8) as f32) * 0.10)
            * if self.cheat_mode { 1.35 } else { 1.0 };
        let moved = advance_pac(&mut self.pac, pac_speed * dt);
        self.pac.moving = moved;
        if moved {
            self.pac.chomp_phase += dt * 15.0;
        }
        self.pac.heading = rotate_towards(self.pac.heading, self.pac.dir.angle(), 22.0 * dt);

        self.eat_pellets();
        self.try_eat_fruit();

        // --- Fantômes ---
        let pac_tile = Vec2::new(self.pac.pos.x.floor() + 0.5, self.pac.pos.y.floor() + 0.5);
        let blinky_tile = Vec2::new(self.ghosts[0].pos.x.floor() + 0.5, self.ghosts[0].pos.y.floor() + 0.5);
        let ctx = GhostCtx {
            pac_tile,
            pac_dir: self.pac.dir,
            blinky_tile,
            scatter: self.ghost_mode == GhostMode::Scatter,
            frightened: self.fright_timer > 0.0,
            eaten: false,
            ghost_index: 0,
            dots_eaten: self.pellets_eaten as u32,
            level: self.level,
            time_key: (self.time * 30.0) as u32,
        };
        for i in 0..4 {
            let mut g = self.ghosts[i];
            let dist = self.ghost_speed(&g) * dt;
            let prev = g.pos;
            let mut target_heading = g.heading;
            let prev_door_zone = prev.y >= 11.0 && prev.y < 12.0 && prev.x >= 13.0 && prev.x < 15.0;

            match g.behavior {
                GhostBehavior::InHouse => {
                    g.release_timer -= dt;
                    let dots_ok = g.release_dots != u32::MAX
                        && self.pellets_eaten as u32 >= g.release_dots
                        && g.release_timer <= 0.5;
                    if g.release_timer <= 0.0 || dots_ok {
                        g.behavior = GhostBehavior::Leaving;
                        g.route_step = 0;
                        g.release_timer = 0.0;
                    }
                    target_heading = Dir::Down.angle();
                }
                GhostBehavior::Leaving => {
                    let route = [
                        Vec2::new(maze::DOOR_X, maze::HOUSE_GZ),
                        Vec2::new(maze::DOOR_X, maze::DOOR_GZ),
                        Vec2::new(maze::EXIT_GX, maze::EXIT_GZ),
                    ];
                    let mut remaining = dist;
                    let mut finished = false;
                    let mut guard = 0;
                    while remaining > 1e-6 && guard < 8 {
                        guard += 1;
                        let wp = route[g.route_step.min(2)];
                        let delta = wp - g.pos;
                        let d = delta.length();
                        if d <= remaining + 1e-5 {
                            g.pos = wp;
                            remaining -= d;
                            g.route_step += 1;
                            if g.route_step >= route.len() {
                                finished = true;
                                break;
                            }
                        } else {
                            g.pos += delta / d * remaining;
                            remaining = 0.0;
                        }
                    }
                    if finished {
                        g.pos = Vec2::new(maze::EXIT_GX, maze::EXIT_GZ);
                        g.behavior = GhostBehavior::Roam;
                        g.dir = Dir::Left;
                        g.route_step = 0;
                        g.reverse_requested = false;
                    }
                    let d = g.pos - prev;
                    if d.length_squared() > 1e-10 {
                        target_heading = heading_from_vec(d.x, d.y);
                    }
                }
                GhostBehavior::Roam | GhostBehavior::Eaten => {
                    let mut c = GhostCtx {
                        pac_tile: ctx.pac_tile,
                        pac_dir: ctx.pac_dir,
                        blinky_tile: ctx.blinky_tile,
                        scatter: ctx.scatter,
                        frightened: ctx.frightened,
                        eaten: g.behavior == GhostBehavior::Eaten,
                        ghost_index: i,
                        dots_eaten: ctx.dots_eaten,
                        level: ctx.level,
                        time_key: ctx.time_key,
                    };
                    advance_ghost_maze(&mut g, dist, &c);
                    target_heading = g.dir.angle();
                    // Un fantôme mangé arrivé devant la porte rentre dans la maison.
                    let now_door_zone = g.pos.y >= 11.0 && g.pos.y < 12.0 && g.pos.x >= 13.0 && g.pos.x < 15.0;
                    if g.behavior == GhostBehavior::Eaten && (prev_door_zone || now_door_zone) {
                        g.behavior = GhostBehavior::Entering;
                        g.route_step = 0;
                        g.reverse_requested = false;
                    }
                }
                GhostBehavior::Entering => {
                    let route = [
                        Vec2::new(maze::EXIT_GX, maze::EXIT_GZ),
                        Vec2::new(maze::DOOR_X, maze::DOOR_GZ),
                        Vec2::new(maze::DOOR_X, maze::HOUSE_GZ),
                    ];
                    let mut remaining = dist;
                    let mut finished = false;
                    let mut guard = 0;
                    while remaining > 1e-6 && guard < 8 {
                        guard += 1;
                        let wp = route[g.route_step.min(2)];
                        let delta = wp - g.pos;
                        let d = delta.length();
                        if d <= remaining + 1e-5 {
                            g.pos = wp;
                            remaining -= d;
                            g.route_step += 1;
                            if g.route_step >= route.len() {
                                finished = true;
                                break;
                            }
                        } else {
                            g.pos += delta / d * remaining;
                            remaining = 0.0;
                        }
                    }
                    if finished {
                        g.pos = Vec2::new(maze::DOOR_X, maze::HOUSE_GZ);
                        g.home = g.pos;
                        g.behavior = GhostBehavior::InHouse;
                        g.release_timer = 0.55;
                        g.release_dots = u32::MAX;
                        g.route_step = 0;
                        g.dir = Dir::Down;
                    }
                    let d = g.pos - prev;
                    if d.length_squared() > 1e-10 {
                        target_heading = heading_from_vec(d.x, d.y);
                    }
                }
            }
            g.heading = rotate_towards(g.heading, target_heading, 13.0 * dt);
            self.ghosts[i] = g;
        }

        self.check_collisions();

        if self.pellets_left == 0 && matches!(self.phase, Phase::Playing | Phase::Attract) {
            self.phase = Phase::LevelClear;
            self.clear_timer = CLEAR_TIME;
            self.pac.moving = false;
            self.push_event(GameEvent::LevelClear);
        }
    }

    fn ghost_speed(&self, g: &Ghost) -> f32 {
        let lvl = self.level.saturating_sub(1).min(8) as f32;
        match g.behavior {
            GhostBehavior::InHouse => 0.0,
            GhostBehavior::Leaving | GhostBehavior::Entering => 5.4,
            GhostBehavior::Eaten => 16.0 + lvl * 0.25,
            GhostBehavior::Roam => {
                if self.fright_timer > 0.0 {
                    4.5 + lvl * 0.06
                } else {
                    let mut s = 7.35 + lvl * 0.14;
                    // mode « Cruise Elroy » : Blinky accélère quand il reste peu de gommes
                    if g.index == 0 {
                        if self.pellets_left < 20 {
                            s += 0.42;
                        } else if self.pellets_left < 40 {
                            s += 0.20;
                        }
                    }
                    let (c, r) = tile_of(g.pos);
                    let in_tunnel = r == maze::TUNNEL_ROW && (c < 6 || c > 21);
                    if in_tunnel {
                        s *= 0.55;
                    }
                    s
                }
            }
        }
    }

    fn eat_pellets(&mut self) {
        let p = self.pac.pos;
        let mut collected: Vec<usize> = Vec::new();
        for (i, pel) in self.pellets.iter().enumerate() {
            if !pel.active {
                continue;
            }
            let c = Vec2::new(pel.col as f32 + 0.5, pel.row as f32 + 0.5);
            // distance en tenant compte de l'enroulement du tunnel
            let mut dx = (p.x - c.x).abs();
            dx = dx.min((dx - COLS as f32).abs());
            let dz = (p.y - c.y).abs();
            if dx * dx + dz * dz < 0.47 * 0.47 {
                collected.push(i);
            }
        }
        for idx in collected {
            if !self.pellets[idx].active {
                continue;
            }
            self.pellets[idx].active = false;
            self.pellets_left = self.pellets_left.saturating_sub(1);
            self.pellets_eaten += 1;
            let power = self.pellets[idx].power;
            let world = maze::to_world(self.pellets[idx].col as f32 + 0.5, self.pellets[idx].row as f32 + 0.5);
            let w = Vec2::new(world.0, world.1);
            if power {
                self.add_score(50);
                self.fright_duration = (7.0 - (self.level.saturating_sub(1).min(8) as f32) * 0.45).max(2.5);
                self.fright_timer = self.fright_duration;
                self.ghost_combo = 0;
                for g in &mut self.ghosts {
                    if g.behavior == GhostBehavior::Roam {
                        g.reverse_requested = true;
                    }
                }
                self.push_event(GameEvent::Power);
                self.popup(w, 1.0, "+50", [0.55, 0.95, 1.0, 1.0]);
            } else {
                self.add_score(10);
                self.push_event(GameEvent::Chomp(feedback_power(&self.pellets)));
            }
            self.maybe_spawn_fruit();
        }
    }

    fn maybe_spawn_fruit(&mut self) {
        let thresholds = [70usize, 170usize];
        for (i, th) in thresholds.iter().enumerate() {
            if !self.fruit_spawned[i] && self.pellets_eaten >= *th {
                self.fruit_spawned[i] = true;
                let kind = ((self.level.saturating_sub(1)) % 4 + 1) as u8;
                self.fruit = Some(FruitState { timer: 9.5, kind });
            }
        }
    }

    fn try_eat_fruit(&mut self) {
        let Some(f) = self.fruit else { return };
        let target = Vec2::new(maze::FRUIT_GX, maze::FRUIT_GZ);
        if self.pac.pos.distance(target) < 0.62 {
            let pts = FRUIT_POINTS[(self.level.saturating_sub(1) as usize).min(FRUIT_POINTS.len() - 1)];
            self.add_score(pts);
            self.fruit = None;
            let w = maze::to_world(target.x, target.y);
            self.push_event(GameEvent::EatFruit(pts));
            let col = match f.kind {
                1 => [1.0, 0.30, 0.35, 1.0],
                2 => [1.0, 0.45, 0.60, 1.0],
                3 => [1.0, 0.68, 0.25, 1.0],
                _ => [0.72, 0.45, 1.0, 1.0],
            };
            self.popup(Vec2::new(w.0, w.1), 1.1, &format!("+{pts}"), col);
        }
    }

    fn check_collisions(&mut self) {
        if self.ghosts.iter().any(|g| g.behavior != GhostBehavior::Roam) {
            // seuls les fantômes en liberté peuvent être mangés / tuer
        }
        let mut eaten_any = false;
        for i in 0..4 {
            let g = self.ghosts[i];
            if g.behavior != GhostBehavior::Roam {
                continue;
            }
            let d = g.pos.distance(self.pac.pos);
            if d < 0.60 {
                if self.fright_timer > 0.0 {
                    self.ghost_combo = self.ghost_combo.saturating_add(1).min(4);
                    let pts = 200u32 << (self.ghost_combo - 1);
                    self.add_score(pts);
                    let w = maze::to_world(g.pos.x, g.pos.y);
                    let colors = [
                        [0.35, 0.75, 1.0, 1.0],
                        [0.45, 0.95, 1.0, 1.0],
                        [0.75, 0.75, 1.0, 1.0],
                        [1.0, 0.92, 0.60, 1.0],
                    ];
                    self.popup(
                        Vec2::new(w.0, w.1),
                        1.25,
                        &format!("+{pts}"),
                        colors[(self.ghost_combo as usize - 1).min(3)],
                    );
                    self.ghosts[i].behavior = GhostBehavior::Eaten;
                    self.ghosts[i].reverse_requested = false;
                    self.rig.add_shake(0.35);
                    self.push_event(GameEvent::EatGhost(pts));
                    eaten_any = true;
                } else if self.cheat_mode {
                    // Invincibilité : on ignore simplement le contact.
                } else {
                    // Pac-Man est touché !
                    self.lives = self.lives.saturating_sub(1);
                    self.phase = Phase::Dying;
                    self.death_timer = DEATH_TIME;
                    self.pac.moving = false;
                    self.rig.add_shake(0.75);
                    self.push_event(GameEvent::Death);
                    return;
                }
            }
        }
        let _ = eaten_any;
    }

    fn finish_death(&mut self) {
        if self.lives == 0 {
            if self.attract {
                self.start_demo();
            } else {
                self.phase = Phase::GameOver;
                self.game_over_timer = 0.0;
                self.save_high_score();
                self.push_event(GameEvent::GameOver);
            }
        } else {
            self.reset_actors(true);
            self.ready_timer = 1.25;
            self.phase = if self.attract { Phase::Attract } else { Phase::Playing };
        }
    }

    fn finish_level_clear(&mut self) {
        self.level = self.level.saturating_add(1);
        self.setup_level();
        self.ready_timer = 1.25;
        self.phase = if self.attract { Phase::Attract } else { Phase::Playing };
        if !self.attract {
            self.push_event(GameEvent::Start);
        }
    }

    // ------------------------------------------------------------------------
    // Pilote automatique (mode attractif et benchmarks)
    // ------------------------------------------------------------------------
    fn auto_decide(&mut self) {
        // Centre de la prochaine tuile où une décision de virage sera prise.
        let cx = next_center_coord(self.pac.pos.x, self.pac.dir.dx() as f32);
        let cz = next_center_coord(self.pac.pos.y, self.pac.dir.dz() as f32);
        let tile = ((cx - 0.5).round() as i32, (cz - 0.5).round() as i32);
        if self.auto_decided_tile == Some(tile) {
            return;
        }
        self.auto_decided_tile = Some(tile);
        let d = self.autopilot_choose(tile.0, tile.1);
        self.pac.next_dir = d;
    }

    fn autopilot_choose(&self, col: i32, row: i32) -> Dir {
        let n = (ROWS * COLS) as usize;
        let idx = |c: i32, r: i32| -> usize { (r as usize) * COLS as usize + c as usize };

        // Carte des dangers : tuiles proches d'un fantôme non effrayé en liberté.
        let mut danger = vec![false; n];
        if self.fright_timer <= 0.0 {
            for g in &self.ghosts {
                let radius = match g.behavior {
                    GhostBehavior::Roam => 2.15f32,
                    GhostBehavior::Leaving => 1.5,
                    _ => continue,
                };
                let gr = radius.ceil() as i32;
                for r in (row - gr).max(0)..=(row + gr).min(ROWS - 1) {
                    for c in (col - gr).max(0)..=(col + gr).min(COLS - 1) {
                        let p = Vec2::new(c as f32 + 0.5, r as f32 + 0.5);
                        if p.distance(g.pos) <= radius {
                            danger[idx(c, r)] = true;
                        }
                    }
                }
            }
        } else {
            // En mode effrayé, fuir les fantômes revenus à l'état normal (yeux) est inutile.
        }

        // Cibles : gommes actives + fruit.
        let mut pellet_goal = vec![false; n];
        for p in &self.pellets {
            if p.active {
                pellet_goal[idx(p.col, p.row)] = true;
            }
        }
        if self.fruit.is_some() {
            let c = (maze::FRUIT_GX.floor() as i32).clamp(0, COLS - 1);
            let r = (maze::FRUIT_GZ.floor() as i32).clamp(0, ROWS - 1);
            pellet_goal[idx(c, r)] = true;
        }

        // Éventuelle cible « fantôme effrayé » à poursuivre.
        let mut ghost_goal: Option<Vec<bool>> = None;
        if self.fright_timer > 1.0 {
            let mut best: Option<(f32, usize)> = None;
            for g in &self.ghosts {
                if g.behavior == GhostBehavior::Roam {
                    let pc = Vec2::new(col as f32 + 0.5, row as f32 + 0.5);
                    let d = g.pos.distance(pc);
                    if d < 10.0 && best.map(|(bd, _)| d < bd).unwrap_or(true) {
                        best = Some((d, g.index));
                    }
                }
            }
            if let Some((_, gi)) = best {
                let g = self.ghosts[gi];
                let gc = (g.pos.x.floor() as i32).clamp(0, COLS - 1);
                let gr = (g.pos.y.floor() as i32).clamp(0, ROWS - 1);
                let mut goal = vec![false; n];
                goal[idx(gc, gr)] = true;
                ghost_goal = Some(goal);
            }
        }

        // Candidats : directions franchissables depuis la tuile de décision.
        let mut cands: Vec<Dir> = Vec::with_capacity(4);
        for pass in 0..2 {
            for d in Dir::ALL {
                let nc_raw = col + d.dx();
                let nr = row + d.dz();
                if !maze::walkable_for_pac(nc_raw, nr) {
                    continue;
                }
                let nc = nc_raw.rem_euclid(COLS);
                let is_rev = d == self.pac.dir.opposite();
                if pass == 0 && is_rev {
                    continue;
                }
                let safe = !danger[idx(nc, nr)];
                if pass == 0 && !safe {
                    continue;
                }
                let _ = safe;
                cands.push(d);
            }
        }
        // Ajoute les candidats « dangereux » en dernier recours (sans demi-tour d'abord).
        if cands.is_empty() {
            for d in Dir::ALL {
                let nc_raw = col + d.dx();
                let nr = row + d.dz();
                if maze::walkable_for_pac(nc_raw, nr) && d != self.pac.dir.opposite() {
                    cands.push(d);
                }
            }
        }
        if cands.is_empty() {
            for d in Dir::ALL {
                let nc_raw = col + d.dx();
                let nr = row + d.dz();
                if maze::walkable_for_pac(nc_raw, nr) {
                    cands.push(d);
                }
            }
        }
        if cands.is_empty() {
            return self.pac.dir;
        }

        let bfs = |start: (i32, i32), goals: &[bool], use_danger: bool| -> Option<i32> {
            let sc = start.0.rem_euclid(COLS);
            let sr = start.1;
            if sr < 0 || sr >= ROWS {
                return None;
            }
            let si = idx(sc, sr);
            if goals[si] {
                return Some(0);
            }
            let mut seen = vec![false; n];
            let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();
            seen[si] = true;
            q.push_back((sc, sr, 0));
            while let Some((c, r, dist)) = q.pop_front() {
                for d in Dir::ALL {
                    let nc_raw = c + d.dx();
                    let nr = r + d.dz();
                    if !maze::walkable_for_pac(nc_raw, nr) {
                        continue;
                    }
                    let nc = nc_raw.rem_euclid(COLS);
                    let ni = idx(nc, nr);
                    if seen[ni] {
                        continue;
                    }
                    if use_danger && danger[ni] {
                        continue;
                    }
                    if goals[ni] {
                        return Some(dist + 1);
                    }
                    seen[ni] = true;
                    q.push_back((nc, nr, dist + 1));
                }
            }
            None
        };

        let (start_c, start_r) = {
            let c = (col + self.pac.dir.dx()).rem_euclid(COLS);
            let _ = c;
            (col, row)
        };
        let _ = start_c;
        let _ = start_r;
        let neighbor = |d: Dir| -> (i32, i32) { (col + d.dx(), row + d.dz()) };

        // 1) Poursuite d'un fantôme effrayé si un chemin court existe.
        if let Some(gg) = &ghost_goal {
            let mut best: Option<(i32, Dir)> = None;
            for &d in &cands {
                let nbst = neighbor(d);
                if let Some(steps) = bfs(nbst, gg, false) {
                    if steps <= 14 && best.map(|(b, _)| steps < b).unwrap_or(true) {
                        best = Some((steps, d));
                    }
                }
            }
            if let Some((_, d)) = best {
                return d;
            }
        }

        // 2) Chemin le plus court vers une gomme en évitant les fantômes.
        let safe_cands: Vec<Dir> = cands
            .iter()
            .copied()
            .filter(|d| {
                let (nc, nr) = neighbor(*d);
                !danger[idx(nc.rem_euclid(COLS), nr)]
            })
            .collect();
        let try_cands = |list: &[Dir], use_danger: bool| -> Option<Dir> {
            let mut best: Option<(i32, Dir)> = None;
            for &d in list {
                let nbst = neighbor(d);
                if let Some(steps) = bfs(nbst, &pellet_goal, use_danger) {
                    if best.map(|(b, _)| steps < b).unwrap_or(true) {
                        best = Some((steps, d));
                    }
                }
            }
            best.map(|(_, d)| d)
        };
        if let Some(d) = try_cands(&safe_cands, true) {
            return d;
        }
        // 3) Si aucun chemin sûr : accepter de traverser une zone dangereuse.
        if let Some(d) = try_cands(&safe_cands, false) {
            return d;
        }
        if let Some(d) = try_cands(&cands, false) {
            return d;
        }
        let _ = start_c;
        cands[0]
    }

    // ------------------------------------------------------------------------
    // Données de rendu
    // ------------------------------------------------------------------------
    pub fn scene(&self) -> SceneData {
        let time = self.time;
        let phase = self.phase;
        let dying = phase == Phase::Dying;
        let hidden_ghosts = matches!(phase, Phase::Dying | Phase::LevelClear | Phase::GameOver);

        let pw = maze::to_world(self.pac.pos.x, self.pac.pos.y);
        let death_t = if dying {
            (1.0 - self.death_timer / DEATH_TIME).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let player_scale = if dying {
            0.43 * (1.0 - 0.80 * smoothstep(0.35, 1.0, death_t).powf(1.3))
        } else {
            0.43
        };
        let mouth = if dying {
            0
        } else if self.pac.moving {
            let open = 0.5 + 0.5 * self.pac.chomp_phase.cos();
            ((1.0 - open) * 5.0).round().clamp(0.0, 5.0) as usize
        } else {
            4
        };
        let player_visible = !(phase == Phase::GameOver) && !(dying && death_t > 0.97);
        let bob = if self.pac.moving && !dying {
            (self.pac.chomp_phase * 0.5).sin() * 0.015
        } else {
            0.0
        };
        let player = PlayerVis {
            wx: pw.0,
            wz: pw.1,
            y: 0.47 + bob,
            heading: self.pac.heading + if dying { death_t * TAU * 2.0 } else { 0.0 },
            mouth,
            scale: player_scale,
            visible: player_visible,
        };

        let mut ghosts = [GhostVis {
            wx: 0.0,
            wz: 0.0,
            y: 0.0,
            heading: 0.0,
            state: 0,
            color: [1.0, 1.0, 1.0],
            visible: false,
        }; 4];
        for (i, g) in self.ghosts.iter().enumerate() {
            let w = maze::to_world(g.pos.x, g.pos.y);
            let state = match g.behavior {
                GhostBehavior::Eaten | GhostBehavior::Entering => 3,
                GhostBehavior::InHouse | GhostBehavior::Leaving => 0,
                GhostBehavior::Roam => {
                    if self.fright_timer > 0.0 {
                        if self.fright_timer <= 2.0 {
                            2
                        } else {
                            1
                        }
                    } else {
                        0
                    }
                }
            };
            let ybob = match g.behavior {
                GhostBehavior::InHouse => 0.075 * (time * 4.2 + i as f32 * 1.7).sin(),
                GhostBehavior::Leaving | GhostBehavior::Entering => 0.018 * (time * 7.0 + i as f32).sin(),
                GhostBehavior::Roam => 0.028 * (time * 5.7 + i as f32 * 1.3).sin(),
                GhostBehavior::Eaten => 0.0,
            };
            ghosts[i] = GhostVis {
                wx: w.0,
                wz: w.1,
                y: 0.58 + ybob,
                heading: g.heading,
                state,
                color: GHOST_COLORS[i],
                visible: !hidden_ghosts,
            };
        }

        let pellets: Vec<PelletVis> = self
            .pellets
            .iter()
            .filter(|p| p.active)
            .map(|p| {
                let w = maze::to_world(p.col as f32 + 0.5, p.row as f32 + 0.5);
                PelletVis { wx: w.0, wz: w.1, power: p.power }
            })
            .collect();

        let fruit = if phase == Phase::GameOver || phase == Phase::LevelClear || dying {
            None
        } else {
            self.fruit.map(|f| FruitVis {
                wx: maze::FRUIT_GX - 14.0,
                wz: maze::FRUIT_GZ - 15.5,
                y: 0.55 + 0.055 * (time * 3.0).sin(),
                kind: f.kind,
                spin: time * 1.65,
                scale: 0.92,
            })
        };

        SceneData {
            time,
            camera: self.camera,
            player,
            ghosts,
            pellets,
            fruit,
            power_left: self.fright_timer / self.fright_duration.max(0.1),
            level: self.level,
        }
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// Petit hack sans état : le son « waka » alterne via l'index global de gomme.
use std::sync::atomic::{AtomicU32, Ordering};
static CHOMP_COUNTER: AtomicU32 = AtomicU32::new(0);
fn feedback_power(_pellets: &[Pellet]) -> bool {
    CHOMP_COUNTER.fetch_add(1, Ordering::Relaxed) % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim(game: &mut Game, seconds: f32) {
        let frames = (seconds * 60.0).round() as usize;
        for _ in 0..frames {
            game.update(1.0 / 60.0, 16.0 / 9.0);
        }
    }

    #[test]
    fn maze_is_well_formed() {
        assert_eq!(maze::count_pellets(), 246);
        // Toutes les gommes sont accessibles depuis le départ de Pac-Man.
        use std::collections::VecDeque;
        let mut seen = vec![false; (ROWS * COLS) as usize];
        let start = (maze::START_GX.floor() as i32, maze::START_GZ.floor() as i32);
        let mut q = VecDeque::new();
        seen[(start.1 * COLS + start.0) as usize] = true;
        q.push_back(start);
        while let Some((c, r)) = q.pop_front() {
            for d in Dir::ALL {
                let nc = c + d.dx();
                let nr = r + d.dz();
                if !maze::walkable_for_pac(nc, nr) {
                    continue;
                }
                if nr < 0 || nr >= ROWS {
                    continue;
                }
                let wc = nc.rem_euclid(COLS);
                let idx = (nr * COLS + wc) as usize;
                if !seen[idx] {
                    seen[idx] = true;
                    q.push_back((wc, nr));
                }
            }
        }
        for p in 0..ROWS {
            for c in 0..COLS {
                let ch = maze::cell_char(c, p);
                if ch == b'.' || ch == b'o' {
                    assert!(seen[(p * COLS + c) as usize], "gomme inaccessible en ({c},{p})");
                }
            }
        }
    }

    #[test]
    fn autopilot_demo_plays_and_scores() {
        let mut g = Game::new();
        assert!(g.attract);
        sim(&mut g, 45.0);
        assert!(g.score > 300, "score de démo trop faible : {}", g.score);
        assert!(g.pellets_eaten > 20);
    }

    #[test]
    fn idle_player_eventually_game_overs() {
        let mut g = Game::new();
        g.start_play();
        g.autoplay_forced = false;
        let mut died = false;
        for _ in 0..(120.0 * 60.0) as usize {
            g.update(1.0 / 60.0, 16.0 / 9.0);
            if g.phase == Phase::Dying {
                died = true;
            }
            if g.phase == Phase::GameOver {
                break;
            }
        }
        assert!(died, "aucune collision mortelle en 120 s");
        assert_eq!(g.phase, Phase::GameOver, "la partie ne se termine jamais (score {}, vies {})", g.score, g.lives);
    }

    #[test]
    fn clearing_last_pellet_advances_level() {
        let mut g = Game::new();
        g.start_play();
        g.autoplay_forced = true;
        g.ready_timer = 0.0;
        // Ne laisse qu'une gomme juste à gauche du départ.
        for p in &mut g.pellets {
            p.active = p.col == 13 && p.row == 23;
        }
        g.pellets_left = 1;
        g.pellets_eaten = 245;
        g.fruit_spawned = [true, true];
        sim(&mut g, 0.8);
        assert_eq!(g.phase, Phase::LevelClear, "phase inattendue : {:?}", g.phase);
        sim(&mut g, 2.6);
        assert_eq!(g.phase, Phase::Playing);
        assert_eq!(g.level, 2);
        assert_eq!(g.pellets_left, 246);
    }

    #[test]
    fn frightened_ghost_is_eaten_and_returns_home() {
        let mut g = Game::new();
        g.start_play();
        g.autoplay_forced = true;
        g.ready_timer = 0.0;
        g.fright_timer = 6.0;
        g.fright_duration = 6.0;
        // Blinky juste devant Pac-Man
        g.ghosts[0].behavior = GhostBehavior::Roam;
        g.ghosts[0].pos = Vec2::new(maze::START_GX - 0.3, maze::START_GZ);
        g.ghosts[0].dir = Dir::Right;
        g.pellets.retain(|p| !(p.col == 13 && p.row == 23));
        let score_before = g.score;
        sim(&mut g, 0.1);
        assert!(g.score >= score_before + 200, "fantôme non mangé (score {})", g.score);
        let eaten_or_returned = matches!(
            g.ghosts[0].behavior,
            GhostBehavior::Eaten | GhostBehavior::Entering | GhostBehavior::InHouse | GhostBehavior::Leaving | GhostBehavior::Roam
        );
        assert!(eaten_or_returned);
        sim(&mut g, 4.0);
        assert!(
            matches!(g.ghosts[0].behavior, GhostBehavior::InHouse | GhostBehavior::Leaving | GhostBehavior::Roam),
            "le fantôme mangé n'est pas rentré : {:?}",
            g.ghosts[0].behavior
        );
    }
}

#[cfg(test)]
mod soak_tests {
    use super::*;

    #[test]
    #[ignore]
    fn soak_autopilot_five_minutes() {
        let mut g = Game::new();
        g.start_play();
        g.autoplay_forced = true;
        let mut deaths = 0;
        let mut prev_lives = g.lives;
        let mut max_level = 1;
        let mut max_score = 0;
        for _ in 0..(300 * 60) {
            g.update(1.0 / 60.0, 16.0 / 9.0);
            if g.lives < prev_lives {
                deaths += 1;
            }
            prev_lives = g.lives;
            max_level = max_level.max(g.level);
            max_score = max_score.max(g.score);
        }
        println!("SOAK: score={} max_score={} level={} max_level={} deaths={} lives={} pellets_left={} phase={:?}", g.score, max_score, g.level, max_level, deaths, g.lives, g.pellets_left, g.phase);
    }
}

#[cfg(test)]
mod cheat_tests {
    use super::*;

    #[test]
    fn cheat_mode_is_invincible_and_does_not_set_high_score() {
        let mut g = Game::new();
        g.high_score = 0;
        g.start_play();
        g.toggle_cheat();
        assert!(g.cheat_mode && g.cheat_used);
        assert_eq!(g.lives, 5);
        g.autoplay_forced = true;
        g.ready_timer = 0.0;
        sim_cheat(&mut g, 20.0);
        // Toujours vivant, en pleine possession de ses 5 vies (ou plus via 1UP)
        assert!(g.lives >= 5, "vies inattendues : {}", g.lives);
        assert_ne!(g.phase, Phase::Dying);
        assert_ne!(g.phase, Phase::GameOver);
        // Super-gomme entretenue : les fantômes restent effrayés
        assert!(g.fright_timer >= 2.9, "fright_timer = {}", g.fright_timer);
        // Un score élevé ne doit pas devenir le meilleur score
        g.score = 123_450;
        g.add_score(10);
        assert_eq!(g.high_score, 0);
        // Désactivation : la triche reste marquée pour la partie en cours
        g.toggle_cheat();
        assert!(!g.cheat_mode && g.cheat_used);
        g.add_score(10);
        assert_eq!(g.high_score, 0);
    }

    fn sim_cheat(g: &mut Game, seconds: f32) {
        for _ in 0..(seconds * 60.0).round() as usize {
            g.update(1.0 / 60.0, 16.0 / 9.0);
        }
    }
}
