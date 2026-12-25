//! NEON CHOMP RT — Pac-Man 3D en Rust, ray tracing matériel Vulkan.
//! Lancement : `cargo run --release -- [options]` (voir `--help`).
#![allow(dead_code)]

mod asset;
mod audio;
mod camera;
mod cracktro;
mod game;
mod maze;
mod quality;
mod renderer;
mod ui;

use audio::Audio;
use camera::CamMode;
use cracktro::Cracktro;
use game::{Game, Phase};
use quality::QualityPreset;
use renderer::{DrawKind, Renderer};
use std::sync::Arc;
use std::time::Instant;
use ui::{UiAction, UiBuilder, UiInfo};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

const RENDER_TAG: &str = "VULKAN RT  ·  VK_KHR_RAY_TRACING_PIPELINE";

#[derive(Clone)]
struct Cli {
    width: Option<u32>,
    height: Option<u32>,
    fullscreen: bool,
    vsync: bool,
    quality: QualityPreset,
    scale: Option<f32>,
    headless: bool,
    frames: u64,
    warmup: u64,
    start: bool,
    autoplay: bool,
    cam: CamMode,
    no_audio: bool,
    mute: bool,
    shot: Option<String>,
    about: bool,
    about_time: f32,
    cheat: bool,
    help: bool,
}

impl Default for Cli {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            fullscreen: false,
            vsync: true,
            quality: QualityPreset::Equilibre,
            scale: None,
            headless: false,
            frames: 480,
            warmup: 150,
            start: false,
            autoplay: false,
            cam: CamMode::Diorama,
            no_audio: false,
            mute: false,
            shot: None,
            about: false,
            about_time: 0.0,
            cheat: false,
            help: false,
        }
    }
}

fn print_help() {
    println!(
        "NEON CHOMP RT — Pac-Man 3D ray-traced (Vulkan, Rust)\n\
\n\
UTILISATION :\n\
  neon-chomp-rt [OPTIONS]\n\
\n\
OPTIONS :\n\
  --width <N> --height <N>   Taille de fenêtre (défaut 1600x900) ou de rendu hors écran\n\
  --fullscreen               Démarre en plein écran (F11 en jeu)\n\
  --vsync / --no-vsync       Synchronisation verticale (défaut : activée)\n\
  --quality <perf|balanced|ultra>  Préréglage de qualité (défaut : balanced)\n\
  --scale <0.25..1.5>        Force l'échelle de rendu interne (1.5 = SSAA)\n\
  --start                    Saute le menu et démarre une partie\n\
  --autoplay                 Pilote automatique (démo / benchmark)\n\
  --cam <diorama|poursuite>  Caméra de départ\n\
  --headless                 Rendu hors écran (benchmark / capture), sans fenêtre\n\
  --frames <N>               Nombre de frames mesurées en headless (défaut 480)\n\
  --seconds <S>              Durée simulée mesurée en headless (remplace --frames)\n\
  --warmup <N>               Frames de préchauffage avant mesure (défaut 150)\n\
  --shot <chemin.png>        Sauvegarde la dernière image headless en PNG\n\
  --about                    Démarre directement sur la cracktro « ABOUT »\n\
  --about-time <S>           Position temporelle initiale de la cracktro (secondes)\n\
  --cheat                    Démarre avec le mode triche actif (équivalent F8)\n\
  --no-audio                 Coupe le son\n\
  --mute                     Démarre en sourdine (M en jeu)\n\
  --help                     Affiche cette aide\n\
  (diagnostic souris : lancer avec NC_DEBUG_INPUT=1 dans l'environnement)\n\
\n\
COMMANDES EN JEU :\n\
  Flèches / ZQSD (WASD physique)  Se déplacer\n\
  Entrée / Espace                 Valider (menu, game over)\n\
  P ou Échap                      Pause (Échap : reprendre / menu)\n\
  C                               Changer de caméra (Diorama / Poursuite)\n\
  F2                              Changer de qualité (Performance / Équilibré / Ultra)\n\
  F1 / bouton ABOUT               Ouvrir la cracktro (mega démo sur un seul écran)\n\
  F8                              Activer / désactiver le mode triche\n\
  M                               Couper / rétablir le son\n\
  F11                             Plein écran\n\
  Souris                          Cliquer sur les boutons du menu"
    );
}

fn parse_cli() -> Result<Cli, String> {
    let mut c = Cli::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let mut need = |name: &str| -> Result<String, String> {
            i += 1;
            args.get(i).cloned().ok_or_else(|| format!("option {name} : valeur manquante"))
        };
        match a {
            "--help" | "-h" => c.help = true,
            "--fullscreen" => c.fullscreen = true,
            "--vsync" => c.vsync = true,
            "--no-vsync" => c.vsync = false,
            "--headless" => c.headless = true,
            "--start" | "--play" => c.start = true,
            "--autoplay" => c.autoplay = true,
            "--no-audio" => c.no_audio = true,
            "--mute" => c.mute = true,
            "--about" => c.about = true,
            "--cheat" => c.cheat = true,
            "--about-time" => {
                c.about_time = need("--about-time")?.parse().map_err(|_| "temps about invalide")?;
            }
            "--width" => c.width = Some(need("--width")?.parse().map_err(|_| "largeur invalide")?),
            "--height" => c.height = Some(need("--height")?.parse().map_err(|_| "hauteur invalide")?),
            "--frames" => c.frames = need("--frames")?.parse().map_err(|_| "nombre de frames invalide")?,
            "--warmup" => c.warmup = need("--warmup")?.parse().map_err(|_| "warmup invalide")?,
            "--seconds" => {
                let s: f32 = need("--seconds")?.parse().map_err(|_| "durée invalide")?;
                c.frames = (s.max(0.1) * 60.0).round() as u64;
            }
            "--scale" => {
                let s: f32 = need("--scale")?.parse().map_err(|_| "échelle invalide")?;
                c.scale = Some(s.clamp(0.25, 1.5));
            }
            "--quality" => {
                let s = need("--quality")?;
                c.quality = QualityPreset::parse(&s).ok_or_else(|| format!("qualité inconnue : {s}"))?;
            }
            "--cam" => {
                let s = need("--cam")?;
                c.cam = match s.to_ascii_lowercase().as_str() {
                    "diorama" => CamMode::Diorama,
                    "poursuite" | "chase" | "zoom" => CamMode::Poursuite,
                    _ => return Err(format!("caméra inconnue : {s}")),
                };
            }
            "--shot" => c.shot = Some(need("--shot")?),
            other => return Err(format!("option inconnue : {other} (voir --help)")),
        }
        i += 1;
    }
    Ok(c)
}

fn prepare_game(cli: &Cli) -> Game {
    let mut g = Game::new();
    if cli.start || cli.autoplay {
        g.start_play();
        g.autoplay_forced = cli.autoplay;
    }
    g.rig.mode = cli.cam;
    if cli.cheat {
        g.toggle_cheat();
    }
    g.take_events();
    g
}

// ----------------------------------------------------------------------------
// Mode hors écran : benchmark + capture PNG
// ----------------------------------------------------------------------------
fn draw_cracktro_once(
    renderer: &mut Renderer,
    ui: &mut UiBuilder,
    crack: &mut Cracktro,
    w: u32,
    h: u32,
    dt: f32,
    mouse: Option<(f32, f32)>,
) -> Result<(), String> {
    crack.update(dt);
    ui.begin_frame(w as f32, h as f32, mouse);
    cracktro::build_overlay(ui, crack);
    if ui.atlas.take_dirty() {
        unsafe { renderer.upload_font_atlas(&ui.atlas.pixels)? };
    }
    let params = crack.params(w as f32, h as f32);
    renderer.draw_cracktro(&params, Some(ui))?;
    Ok(())
}

fn run_headless(cli: &Cli) -> Result<(), String> {
    let (w, h) = (cli.width.unwrap_or(1920), cli.height.unwrap_or(1080));
    let mut game = prepare_game(cli);
    let mut renderer = Renderer::new(None, w, h, true, false, cli.quality, cli.scale)?;
    let (ow, oh) = renderer.output_extent();
    let (rw, rh) = renderer.render_extent();
    let aspect = ow as f32 / oh.max(1) as f32;
    let dt = 1.0 / 60.0;

    if cli.about {
        // Rendu hors écran de la cracktro (captures / benchmark de la démo).
        let mut crack = Cracktro::new(cli.about_time);
        let mut ui = UiBuilder::new();
        for _ in 0..cli.warmup {
            draw_cracktro_once(&mut renderer, &mut ui, &mut crack, ow, oh, dt, None)?;
        }
        renderer.wait_idle()?;
        renderer.reset_stats();
        let t0 = Instant::now();
        for _ in 0..cli.frames {
            draw_cracktro_once(&mut renderer, &mut ui, &mut crack, ow, oh, dt, None)?;
        }
        renderer.wait_idle()?;
        let elapsed = t0.elapsed().as_secs_f32().max(1e-6);
        let gpu_ms = renderer.gpu_ms_average();
        println!("=== NEON CHOMP RT · cracktro (hors écran) ===");
        println!("GPU          : {}", renderer.device_name);
        println!("Cracktro     : mega démo — tous les effets sur un seul écran ({} s, fade {:.2})", crack.time, crack.fade());
        println!("Sortie       : {}x{}", ow, oh);
        println!("Frames       : {} en {:.2} s → {:.1} ips (bout-en-bout)", cli.frames, elapsed, cli.frames as f32 / elapsed);
        println!("Temps GPU    : {:.2} ms en moyenne → {:.1} ips", gpu_ms, if gpu_ms > 1e-4 { 1000.0 / gpu_ms } else { 0.0 });
        if let Some(path) = &cli.shot {
            if let Some(parent) = std::path::Path::new(path).parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            renderer.save_headless_png(path)?;
            println!("Capture      : {path}");
        }
        renderer.shutdown();
        return Ok(());
    }

    // Pré lac : laisse le jeu défiler (READY, caméra, pilote auto...)
    let mut ui = UiBuilder::new();
    let draw_one = |game: &Game, renderer: &mut Renderer, ui: &mut UiBuilder, fps: f32| -> Result<(), String> {
        ui.begin_frame(ow as f32, oh as f32, None);
        let info = UiInfo {
            fps,
            quality_label: renderer.quality_label(),
            mouse_phys: None,
            render_tag: RENDER_TAG,
        };
        ui.build(game, &info);
        if ui.atlas.take_dirty() {
            unsafe { renderer.upload_font_atlas(&ui.atlas.pixels)? };
        }
        let scene = game.scene();
        renderer.draw(&scene, Some(ui), game.time)?;
        Ok(())
    };
    for _ in 0..cli.warmup {
        game.update(dt, aspect);
        draw_one(&game, &mut renderer, &mut ui, 60.0)?;
    }
    renderer.wait_idle()?;
    renderer.reset_stats();

    let t0 = Instant::now();
    let mut fps_disp = 60.0f32;
    for i in 0..cli.frames {
        game.update(dt, aspect);
        draw_one(&game, &mut renderer, &mut ui, fps_disp)?;
        if i == 30 {
            fps_disp = 60.0;
        }
    }
    renderer.wait_idle()?;
    let elapsed = t0.elapsed().as_secs_f32();
    let (rw2, rh2) = renderer.render_extent();
    let _ = (rw, rh, rw2, rh2);

    let gpu_ms = renderer.gpu_ms_average();
    let cpu_fps = cli.frames as f32 / elapsed.max(1e-6);
    let gpu_fps = if gpu_ms > 1e-4 { 1000.0 / gpu_ms } else { 0.0 };
    let s = renderer.settings;
    let (rw, rh) = renderer.render_extent();
    println!("=== NEON CHOMP RT · benchmark hors écran ===");
    println!("GPU          : {}", renderer.device_name);
    println!("Qualité      : {} (échelle {:.0} % · {}x{} interne → {}x{})", s.preset.label(), s.scale * 100.0, rw, rh, ow, oh);
    println!(
        "Ray tracing  : réflexions {}, ombres ponctuelles {}, AO {}, FXAA {}, bloom {}",
        if s.reflections { "ON" } else { "OFF" },
        s.point_shadows,
        match s.ao_samples { 0 => "OFF", 1 => "1 rayon", _ => "2 rayons" },
        if s.fxaa { "ON" } else { "OFF" },
        if s.bloom { "ON" } else { "OFF" }
    );
    println!("Frames       : {} en {:.2} s (simulation 60 Hz)", cli.frames, elapsed);
    println!("Débit CPU    : {:.1} images/s ({:.2} ms/frame)", cpu_fps, 1000.0 / cpu_fps.max(1e-6));
    println!("Temps GPU    : {:.2} ms en moyenne → {:.1} images/s (timestamps Vulkan)", gpu_ms, gpu_fps);
    println!("Échantillons : {} mesures GPU", renderer.gpu_samples());

    if let Some(path) = &cli.shot {
        if let Some(parent) = std::path::Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        renderer.save_headless_png(path)?;
        println!("Capture      : {path}");
    }
    renderer.shutdown();
    game.save_high_score();
    Ok(())
}

// ----------------------------------------------------------------------------
// Application fenêtrée
// ----------------------------------------------------------------------------
struct App {
    cli: Cli,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    game: Game,
    cracktro: Option<Cracktro>,
    ui: UiBuilder,
    audio: Audio,
    mouse_phys: Option<(f32, f32)>,
    last_frame: Instant,
    fps: f32,
    fps_timer: f32,
    fps_frames: u32,
    reported_error: bool,
    debug_input: bool,
}

impl App {
    fn new(cli: Cli) -> Self {
        let game = prepare_game(&cli);
        let mut audio = Audio::new(!cli.no_audio);
        if cli.mute {
            audio.toggle_mute();
        }
        audio.set_music_playing(true);
        let cracktro = if cli.about {
            Some(Cracktro::new(cli.about_time))
        } else {
            None
        };
        Self {
            cli,
            window: None,
            renderer: None,
            game,
            cracktro,
            ui: UiBuilder::new(),
            audio,
            mouse_phys: None,
            last_frame: Instant::now(),
            fps: 60.0,
            fps_timer: 0.0,
            fps_frames: 0,
            reported_error: false,
            debug_input: std::env::var("NC_DEBUG_INPUT").is_ok(),
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, msg: &str) {
        if !self.reported_error {
            eprintln!("[erreur] {msg}");
            self.reported_error = true;
        }
        self.game.save_high_score();
        if let Some(mut r) = self.renderer.take() {
            r.shutdown();
        }
        event_loop.exit();
    }

    fn quit(&mut self, event_loop: &ActiveEventLoop) {
        self.game.save_high_score();
        // Le renderer est retiré de l'App AVANT event_loop.exit() : des
        // événements RedrawRequested déjà en file peuvent encore être
        // distribués, et draw_frame doit alors s'arrêter proprement au lieu
        // d'utiliser un device Vulkan détruit (crash à la fermeture).
        if let Some(mut r) = self.renderer.take() {
            r.shutdown();
        }
        event_loop.exit();
    }

    /// Clic gauche hors bouton : sur l'écran titre, n'importe quel clic lance
    /// la partie ; en pause, il reprend. Cela pardonne un clic de focus du
    /// gestionnaire de fenêtres ou une position de pointeur non encore reçue.
    fn fallback_click(&mut self, event_loop: &ActiveEventLoop, had_position: bool) {
        if self.debug_input {
            eprintln!("[input] clic hors bouton (position connue: {had_position})");
        }
        if self.cracktro.is_some() {
            return;
        }
        if self.game.attract {
            self.handle_action(UiAction::Play, event_loop);
        } else if self.game.phase == Phase::Paused {
            self.handle_action(UiAction::Resume, event_loop);
        }
    }

    fn handle_action(&mut self, action: UiAction, event_loop: &ActiveEventLoop) {
        if self.debug_input {
            eprintln!("[input] action menu : {action:?}");
        }
        match action {
            UiAction::None => {}
            UiAction::Play => {
                self.audio.play_ui_select();
                let mode = self.game.rig.mode;
                self.game.start_play();
                self.game.rig.mode = mode;
            }
            UiAction::ToggleCamera => {
                if !self.game.attract {
                    self.game.rig.toggle_mode();
                } else {
                    // En mode attract, on choisit la caméra qui sera utilisée en jeu.
                    self.game.rig.mode = self.game.rig.mode.next();
                }
                self.audio.play_ui_move();
            }
            UiAction::ToggleQuality => {
                self.game_quality_next();
                self.audio.play_ui_move();
            }
            UiAction::Quit => self.quit(event_loop),
            UiAction::Resume => {
                if self.game.phase == Phase::Paused {
                    self.game.toggle_pause();
                    self.audio.play_ui_select();
                }
            }
            UiAction::Restart => {
                self.audio.play_ui_select();
                let mode = self.game.rig.mode;
                self.game.restart();
                self.game.rig.mode = mode;
            }
            UiAction::ToTitle => {
                self.audio.play_ui_select();
                self.game.to_title();
            }
            UiAction::About => {
                self.audio.play_ui_select();
                self.cracktro = Some(Cracktro::new(0.0));
            }
            UiAction::CloseAbout => {
                self.audio.play_ui_move();
                self.cracktro = None;
            }
            UiAction::ToggleCheat => {
                self.audio.play_ui_select();
                self.game.toggle_cheat();
                if self.debug_input {
                    eprintln!("[input] mode triche = {}", self.game.cheat_mode);
                }
            }
        }
    }

    fn game_quality_next(&mut self) -> QualityPreset {
        // La qualité courante est portée par le renderer ; on la duplique ici
        // pour pouvoir basculer même si le renderer n'est pas encore prêt.
        if let Some(r) = &mut self.renderer {
            r.cycle_quality();
            return r.quality;
        }
        self.cli.quality
    }

    fn toggle_fullscreen(&self) {
        if let Some(w) = &self.window {
            if w.fullscreen().is_some() {
                w.set_fullscreen(None);
            } else {
                w.set_fullscreen(Some(Fullscreen::Borderless(None)));
            }
        }
    }

    fn handle_key(&mut self, code: KeyCode, event_loop: &ActiveEventLoop) {
        // ----- Mode cracktro : navigation dédiée -----
        if self.cracktro.is_some() {
            match code {
                KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space | KeyCode::Backspace | KeyCode::F1 => {
                    self.handle_action(UiAction::CloseAbout, event_loop);
                }
                KeyCode::F8 => self.handle_action(UiAction::ToggleCheat, event_loop),
                KeyCode::KeyM => self.audio.toggle_mute(),
                KeyCode::F11 => self.toggle_fullscreen(),
                _ => {}
            }
            return;
        }
        match code {
            KeyCode::ArrowUp | KeyCode::KeyW => self.game.set_direction(game::Dir::Up),
            KeyCode::ArrowDown | KeyCode::KeyS => self.game.set_direction(game::Dir::Down),
            KeyCode::ArrowLeft | KeyCode::KeyA => self.game.set_direction(game::Dir::Left),
            KeyCode::ArrowRight | KeyCode::KeyD => self.game.set_direction(game::Dir::Right),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => match self.game.phase {
                Phase::Attract if self.game.attract => self.handle_action(UiAction::Play, event_loop),
                Phase::GameOver => self.handle_action(UiAction::Restart, event_loop),
                Phase::Paused => self.handle_action(UiAction::Resume, event_loop),
                _ => {}
            },
            KeyCode::Escape => match self.game.phase {
                Phase::Attract if self.game.attract => self.quit(event_loop),
                Phase::Playing => {
                    self.game.toggle_pause();
                    self.audio.play_ui_move();
                }
                Phase::Paused => self.handle_action(UiAction::Resume, event_loop),
                Phase::GameOver => self.handle_action(UiAction::ToTitle, event_loop),
                _ => {}
            },
            KeyCode::KeyP => {
                if matches!(self.game.phase, Phase::Playing | Phase::Paused) {
                    self.game.toggle_pause();
                    self.audio.play_ui_move();
                }
            }
            KeyCode::KeyC => {
                if !self.game.attract {
                    self.game.rig.toggle_mode();
                    self.audio.play_ui_move();
                }
            }
            KeyCode::F2 => {
                self.game_quality_next();
                self.audio.play_ui_move();
            }
            KeyCode::KeyM => {
                self.audio.toggle_mute();
            }
            KeyCode::F11 => self.toggle_fullscreen(),
            KeyCode::F1 => {
                if self.game.attract {
                    self.handle_action(UiAction::About, event_loop);
                }
            }
            KeyCode::F8 => self.handle_action(UiAction::ToggleCheat, event_loop),
            _ => {}
        }
    }

    fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() || self.renderer.is_none() {
            return;
        }
        let now = Instant::now();
        let raw_dt = (now - self.last_frame).as_secs_f32();
        self.last_frame = now;
        // Premier rendu ou fenêtre réveillée : évite les pas de temps géants.
        let dt = if raw_dt <= 0.0 || raw_dt > 0.25 { 1.0 / 60.0 } else { raw_dt };

        // FPS lissé sur ~0,5 s
        self.fps_timer += dt;
        self.fps_frames += 1;
        if self.fps_timer >= 0.5 {
            let measured = self.fps_frames as f32 / self.fps_timer;
            self.fps = self.fps * 0.35 + measured * 0.65;
            self.fps_timer = 0.0;
            self.fps_frames = 0;
        }

        // 0) Cracktro « ABOUT » : démo plein écran, la simulation est en pause
        if self.cracktro.is_some() {
            let (w, h) = {
                let r = self.renderer.as_ref().unwrap();
                r.output_extent()
            };
            if w == 0 || h == 0 {
                return;
            }
            self.cracktro.as_mut().unwrap().update(dt);
            self.ui.begin_frame(w as f32, h as f32, self.mouse_phys);
            cracktro::build_overlay(&mut self.ui, self.cracktro.as_ref().unwrap());
            if self.ui.atlas.take_dirty() {
                let res = unsafe { self.renderer.as_mut().unwrap().upload_font_atlas(&self.ui.atlas.pixels) };
                if let Err(e) = res {
                    self.fail(event_loop, &format!("upload atlas de police (cracktro) : {e}"));
                    return;
                }
            }
            let params = self.cracktro.as_ref().unwrap().params(w as f32, h as f32);
            let res = self.renderer.as_mut().unwrap().draw_cracktro(&params, Some(&self.ui));
            if let Err(e) = res {
                self.fail(event_loop, &format!("rendu cracktro : {e}"));
                return;
            }
            if let Some(win) = &self.window {
                win.request_redraw();
            }
            return;
        }

        // 1) Simulation
        let aspect = {
            let r = self.renderer.as_ref().unwrap();
            let (w, h) = r.output_extent();
            w as f32 / h.max(1) as f32
        };
        self.game.update(dt, aspect);
        for ev in self.game.take_events() {
            self.audio.handle_event(ev);
        }

        // 2) Interface
        let (w, h) = {
            let r = self.renderer.as_ref().unwrap();
            r.output_extent()
        };
        if w == 0 || h == 0 {
            return;
        }
        self.ui.begin_frame(w as f32, h as f32, self.mouse_phys);
        {
            let r = self.renderer.as_ref().unwrap();
            let info = UiInfo {
                fps: self.fps,
                quality_label: r.quality_label(),
                mouse_phys: self.mouse_phys,
                render_tag: RENDER_TAG,
            };
            self.ui.build(&self.game, &info);
        }

        // 3) Rendu
        let scene = self.game.scene();
        let r = self.renderer.as_mut().unwrap();
        if self.ui.atlas.take_dirty() {
            if let Err(e) = unsafe { r.upload_font_atlas(&self.ui.atlas.pixels) } {
                self.fail(event_loop, &format!("upload atlas de police : {e}"));
                return;
            }
        }
        match r.draw(&scene, Some(&self.ui), self.game.time) {
            Ok(DrawKind::Skipped) => {}
            Ok(_) => {}
            Err(e) => {
                self.fail(event_loop, &format!("rendu Vulkan : {e}"));
                return;
            }
        }
        if let Some(win) = &self.window {
            win.request_redraw();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (req_w, req_h) = (self.cli.width.unwrap_or(1600), self.cli.height.unwrap_or(900));
        let mut attrs = Window::default_attributes()
            .with_title("NEON CHOMP RT — Pac-Man 3D · Ray Tracing Vulkan")
            .with_inner_size(winit::dpi::LogicalSize::new(req_w as f64, req_h as f64))
            .with_min_inner_size(winit::dpi::LogicalSize::new(960.0, 540.0));
        if self.cli.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.fail(event_loop, &format!("création de la fenêtre : {e}"));
                return;
            }
        };
        let size = window.inner_size();
        let renderer = match Renderer::new(
            Some(window.clone()),
            size.width.max(16),
            size.height.max(16),
            false,
            self.cli.vsync,
            self.cli.quality,
            self.cli.scale,
        ) {
            Ok(r) => r,
            Err(e) => {
                self.fail(event_loop, &format!("initialisation Vulkan : {e}"));
                return;
            }
        };
        println!(
            "[NEON CHOMP RT] {} · {} · sortie {}x{}",
            renderer.device_name,
            renderer.quality_label(),
            renderer.output_extent().0,
            renderer.output_extent().1
        );
        self.window = Some(window.clone());
        self.renderer = Some(renderer);
        self.last_frame = Instant::now();
        // Donne le focus clavier/souris au jeu dès l'ouverture (sans cela, le
        // premier clic peut être consommé par le gestionnaire de fenêtres).
        window.focus_window();
        window.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window_id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.quit(event_loop),
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    if let Some(r) = &mut self.renderer {
                        r.resize(size.width, size.height);
                    }
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.draw_frame(event_loop);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed && !event.repeat {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        self.handle_key(code, event_loop);
                    }
                }
            }
            WindowEvent::CursorEntered { .. } => {
                if self.debug_input {
                    eprintln!("[input] curseur entre dans la fenêtre");
                }
                // Sous X11/Wayland, certains gestionnaires de fenêtres ne
                // donnent pas le focus clavier à l'ouverture : on le demande
                // dès que le pointeur entre dans la fenêtre.
                if let Some(w) = &self.window {
                    if !w.has_focus() {
                        w.focus_window();
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_phys = Some((position.x as f32, position.y as f32));
                if self.debug_input {
                    eprintln!("[input] curseur ({:.1}, {:.1})", position.x, position.y);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.mouse_phys = None;
                if self.debug_input {
                    eprintln!("[input] curseur sort de la fenêtre");
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                if state == ElementState::Pressed {
                    if let Some(w) = &self.window {
                        if !w.has_focus() {
                            w.focus_window();
                        }
                    }
                    let known = self.mouse_phys;
                    if self.debug_input {
                        eprintln!("[input] clic gauche pression, position = {known:?}, phase = {:?}", self.game.phase);
                    }
                    if let Some((x, y)) = known {
                        if let Some(action) = self.ui.hit_test_phys(x, y) {
                            self.handle_action(action, event_loop);
                        } else {
                            self.fallback_click(event_loop, true);
                        }
                    } else {
                        self.fallback_click(event_loop, false);
                    }
                }
            }
            WindowEvent::Focused(focused) => {
                if self.debug_input {
                    eprintln!("[input] focus = {focused}");
                }
                if !focused && self.game.phase == Phase::Playing {
                    self.game.toggle_pause();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if self.renderer.is_some() {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.game.save_high_score();
    }
}

fn main() {
    let cli = match parse_cli() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Erreur d'arguments : {e}\n");
            print_help();
            std::process::exit(2);
        }
    };
    if cli.help {
        print_help();
        return;
    }
    if cli.headless {
        if let Err(e) = run_headless(&cli) {
            eprintln!("[erreur headless] {e}");
            std::process::exit(1);
        }
        return;
    }
    let event_loop = match EventLoop::new() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("Impossible de créer la boucle d'événements : {e}");
            std::process::exit(1);
        }
    };
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new(cli);
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("Erreur de la boucle d'événements : {e}");
        std::process::exit(1);
    }
}
