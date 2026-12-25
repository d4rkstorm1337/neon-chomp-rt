//! Audio : bande-son synthwave bouclée + effets arcade (rodio).
//! Tous les WAV sont générés par `assets/audio/generate_audio.py`.

use crate::game::GameEvent;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::io::Cursor;

const MUSIC: &[u8] = include_bytes!("../assets/audio/music_loop.wav");
const WAKA0: &[u8] = include_bytes!("../assets/audio/waka_0.wav");
const WAKA1: &[u8] = include_bytes!("../assets/audio/waka_1.wav");
const POWER: &[u8] = include_bytes!("../assets/audio/power.wav");
const EAT_GHOST: &[u8] = include_bytes!("../assets/audio/eat_ghost.wav");
const FRUIT: &[u8] = include_bytes!("../assets/audio/fruit.wav");
const DEATH: &[u8] = include_bytes!("../assets/audio/death.wav");
const EXTRA_LIFE: &[u8] = include_bytes!("../assets/audio/extra_life.wav");
const LEVEL_CLEAR: &[u8] = include_bytes!("../assets/audio/level_clear.wav");
const START: &[u8] = include_bytes!("../assets/audio/start.wav");
const GAME_OVER: &[u8] = include_bytes!("../assets/audio/game_over.wav");
const UI_MOVE: &[u8] = include_bytes!("../assets/audio/ui_move.wav");
const UI_SELECT: &[u8] = include_bytes!("../assets/audio/ui_select.wav");

const MUSIC_VOLUME: f32 = 0.34;

pub struct Audio {
    device: Option<MixerDeviceSink>,
    music: Option<Player>,
    pub muted: bool,
    pub available: bool,
}

impl Audio {
    pub fn new(enabled: bool) -> Self {
        let mut a = Self {
            device: None,
            music: None,
            muted: false,
            available: false,
        };
        if !enabled {
            return a;
        }
        match DeviceSinkBuilder::open_default_sink() {
            Ok(dev) => {
                let music = Player::connect_new(dev.mixer());
                let decoded = Decoder::try_from(Cursor::new(MUSIC));
                match decoded {
                    Ok(src) => {
                        music.set_volume(MUSIC_VOLUME);
                        music.append(src.repeat_infinite());
                        music.pause();
                        a.music = Some(music);
                        a.available = true;
                    }
                    Err(e) => eprintln!("[audio] décodage musique impossible : {e}"),
                }
                a.device = Some(dev);
            }
            Err(e) => {
                eprintln!("[audio] aucune sortie audio disponible ({e}) — le jeu reste silencieux");
            }
        }
        a
    }

    pub fn set_music_playing(&mut self, playing: bool) {
        if let Some(m) = &self.music {
            if playing {
                m.play();
            } else {
                m.pause();
            }
        }
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if let Some(m) = &self.music {
            m.set_volume(if self.muted { 0.0 } else { MUSIC_VOLUME });
        }
    }

    fn play(&self, bytes: &'static [u8], volume: f32) {
        if self.muted {
            return;
        }
        let Some(dev) = &self.device else { return };
        let Ok(src) = Decoder::try_from(Cursor::new(bytes)) else {
            return;
        };
        let p = Player::connect_new(dev.mixer());
        p.set_volume(volume);
        p.append(src);
        p.detach();
    }

    pub fn play_ui_move(&self) {
        self.play(UI_MOVE, 0.35);
    }

    pub fn play_ui_select(&self) {
        self.play(UI_SELECT, 0.42);
    }

    pub fn handle_event(&mut self, ev: GameEvent) {
        match ev {
            GameEvent::Chomp(alt) => self.play(if alt { WAKA1 } else { WAKA0 }, 0.32),
            GameEvent::Power => self.play(POWER, 0.45),
            GameEvent::EatGhost(_) => self.play(EAT_GHOST, 0.5),
            GameEvent::EatFruit(_) => self.play(FRUIT, 0.5),
            GameEvent::Death => self.play(DEATH, 0.55),
            GameEvent::ExtraLife => self.play(EXTRA_LIFE, 0.45),
            GameEvent::LevelClear => self.play(LEVEL_CLEAR, 0.45),
            GameEvent::Start => self.play(START, 0.45),
            GameEvent::GameOver => self.play(GAME_OVER, 0.5),
        }
    }
}
