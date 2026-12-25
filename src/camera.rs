//! Caméras : diorama complet, poursuite rapprochée et orbite cinématique.

use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CamMode {
    Diorama,
    Poursuite,
}

impl CamMode {
    pub fn next(self) -> Self {
        match self {
            CamMode::Diorama => CamMode::Poursuite,
            CamMode::Poursuite => CamMode::Diorama,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CamMode::Diorama => "DIORAMA",
            CamMode::Poursuite => "POURSUITE",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub pos: Vec3,
    pub target: Vec3,
    pub fov_y: f32,
    pub aspect: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct CameraBasis {
    pub right: Vec3,
    pub up: Vec3,
    pub fwd: Vec3,
    pub tan_half: f32,
    pub aspect: f32,
}

impl Camera {
    pub fn basis(&self) -> CameraBasis {
        let fwd = (self.target - self.pos).normalize_or_zero();
        let right = fwd.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(fwd).normalize_or_zero();
        CameraBasis {
            right,
            up,
            fwd,
            tan_half: (self.fov_y * 0.5).tan(),
            aspect: self.aspect,
        }
    }

    /// Projette un point monde en pixels (origine en haut à gauche).
    pub fn project(&self, p: Vec3, width: f32, height: f32) -> Option<(f32, f32)> {
        let b = self.basis();
        let rel = p - self.pos;
        let depth = rel.dot(b.fwd);
        if depth <= 0.05 {
            return None;
        }
        let x = rel.dot(b.right) / (depth * b.tan_half * b.aspect);
        let y = rel.dot(b.up) / (depth * b.tan_half);
        Some(((x * 0.5 + 0.5) * width, (1.0 - (y * 0.5 + 0.5)) * height))
    }
}

pub struct CameraRig {
    pub mode: CamMode,
    pub shake: f32,
    orbit_angle: f32,
    chase_target: Vec3,
    chase_initialized: bool,
    last_mode: CamMode,
}

impl CameraRig {
    pub fn new() -> Self {
        Self {
            mode: CamMode::Diorama,
            shake: 0.0,
            orbit_angle: 0.62,
            chase_target: Vec3::ZERO,
            chase_initialized: false,
            last_mode: CamMode::Diorama,
        }
    }

    pub fn toggle_mode(&mut self) {
        self.mode = self.mode.next();
        self.chase_initialized = false;
        self.last_mode = self.mode;
    }

    pub fn add_shake(&mut self, amount: f32) {
        self.shake = (self.shake + amount).min(1.0);
    }

    /// Calcule la caméra du cadre. `attract` force l'orbite cinématique.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        dt: f32,
        attract: bool,
        player_world: Vec2,
        player_dir: Vec2,
        aspect: f32,
        time: f32,
        frame: u32,
    ) -> Camera {
        // Dissipation du tremblement
        self.shake = (self.shake - dt * 2.4).max(0.0);

        let mut cam = if attract {
            self.orbit_angle += dt * 0.075;
            let radius = 33.4 + 1.2 * (time * 0.11).sin();
            let height = 23.6 + 1.4 * (time * 0.17 + 1.0).sin();
            let pos = Vec3::new(self.orbit_angle.sin() * radius, height, self.orbit_angle.cos() * radius);
            let target = Vec3::new(0.0, 0.2, 0.3);
            Camera { pos, target, fov_y: 40f32.to_radians(), aspect }
        } else {
            match self.mode {
                CamMode::Diorama => self.diorama(player_world, aspect, time),
                CamMode::Poursuite => self.poursuite(dt, player_world, player_dir, aspect, time),
            }
        };

        // Tremblement d'écran (explosions de fantômes, mort)
        if self.shake > 0.001 {
            let amp = self.shake * self.shake * 0.38;
            let ph = time * 48.0;
            cam.pos += Vec3::new((ph * 1.31).sin() * amp, (ph * 1.73 + 1.1).sin() * amp * 0.55, 0.0);
            cam.target += Vec3::new((ph * 1.11 + 0.4).sin() * amp * 1.6, (ph * 1.57).sin() * amp * 0.8, 0.0);
        }
        self.last_mode = self.mode;
        let _ = frame;
        cam
    }

    fn diorama(&self, player_world: Vec2, aspect: f32, time: f32) -> Camera {
        let pitch = 62.0f32.to_radians();
        let fov_y = 35.0f32.to_radians();
        let tan_half = (fov_y * 0.5).tan();
        // Léger parallaxe vers le joueur pour garder la scène vivante
        let follow = Vec3::new(player_world.x * 0.045, 0.0, player_world.y * 0.035);
        let sway = Vec3::new((time * 0.21).sin() * 0.05, 0.0, (time * 0.17).cos() * 0.05);
        let target = Vec3::new(0.0, 0.0, 1.35) + follow + sway;

        // Recherche par dichotomie de la distance minimale pour cadrer tout le labyrinthe.
        let corners: [Vec3; 16] = [
            Vec3::new(-14.35, 0.0, -15.85), Vec3::new(14.35, 0.0, -15.85),
            Vec3::new(-14.35, 0.0, 15.85), Vec3::new(14.35, 0.0, 15.85),
            Vec3::new(-14.35, 1.1, -15.85), Vec3::new(14.35, 1.1, -15.85),
            Vec3::new(-14.35, 1.1, 15.85), Vec3::new(14.35, 1.1, 15.85),
            // quelques points des bords pour la perspective
            Vec3::new(-14.35, 0.0, 0.0), Vec3::new(14.35, 0.0, 0.0),
            Vec3::new(0.0, 0.0, -15.85), Vec3::new(0.0, 0.0, 15.85),
            Vec3::new(-14.35, 0.0, -10.0), Vec3::new(14.35, 0.0, -10.0),
            Vec3::new(-14.35, 0.0, 10.0), Vec3::new(14.35, 0.0, 10.0),
        ];
        let offset = Vec3::new(0.0, pitch.sin(), pitch.cos());
        let fits = |dist: f32| -> bool {
            let pos = target + offset * dist;
            let fwd = (target - pos).normalize();
            let right = fwd.cross(Vec3::Y).normalize();
            let up = right.cross(fwd);
            for c in corners {
                let rel = c - pos;
                let depth = rel.dot(fwd);
                if depth <= 0.1 {
                    return false;
                }
                let nx = rel.dot(right) / (depth * tan_half * aspect);
                let ny = rel.dot(up) / (depth * tan_half);
                if nx.abs() > 0.955 || ny.abs() > 0.935 {
                    return false;
                }
            }
            true
        };
        let mut lo = 22.0f32;
        let mut hi = 140.0f32;
        for _ in 0..28 {
            let mid = 0.5 * (lo + hi);
            if fits(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let pos = target + offset * hi;
        Camera { pos, target, fov_y, aspect }
    }

    fn poursuite(&mut self, dt: f32, player_world: Vec2, player_dir: Vec2, aspect: f32, _time: f32) -> Camera {
        let p = Vec3::new(player_world.x, 0.25, player_world.y);
        let desired = p + Vec3::new(player_dir.x * 0.95, 0.0, player_dir.y * 0.95);
        if !self.chase_initialized || self.last_mode != CamMode::Poursuite {
            self.chase_target = desired;
            self.chase_initialized = true;
        } else {
            let k = 1.0 - (-dt * 5.5).exp();
            self.chase_target = self.chase_target.lerp(desired, k.clamp(0.0, 1.0));
        }
        // Garde la cible dans les limites du labyrinthe
        self.chase_target.x = self.chase_target.x.clamp(-14.0, 14.0);
        self.chase_target.z = self.chase_target.z.clamp(-15.5, 15.5);

        let fov_y = 42.0f32.to_radians();
        let offset = Vec3::new(0.0, 11.9, 8.1);
        let mut pos = self.chase_target + offset;
        // Sur les écrans étroits, recule un peu pour ne pas couper les côtés.
        if aspect < 1.5 {
            let k = (1.5 - aspect) * 1.4;
            pos += Vec3::new(0.0, 4.0 * k, 2.8 * k);
        }
        let target = self.chase_target + Vec3::new(0.0, 0.15, -0.55);
        Camera { pos, target, fov_y, aspect }
    }
}

/// Rotation angulaire la plus courte, limitée à `max_step`.
pub fn rotate_towards(current: f32, target: f32, max_step: f32) -> f32 {
    let mut d = (target - current) % TAU;
    if d > PI {
        d -= TAU;
    } else if d < -PI {
        d += TAU;
    }
    (current + d.clamp(-max_step, max_step)).rem_euclid(TAU)
}

/// Angle de lacet pour orienter le +X local d'un modèle vers (dx, dz).
pub fn heading_from_vec(dx: f32, dz: f32) -> f32 {
    if dx.abs() + dz.abs() < 1e-6 {
        0.0
    } else {
        (-dz).atan2(dx).rem_euclid(TAU)
    }
}
