//! What the app remembers between runs: saved setups, macros, lighting per effect.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::proto::lighting::{EFFECTS, Lighting};
use crate::proto::macros::Macro;
use crate::proto::{Action, Layer, LayerId};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct State {
    pub setups: Vec<Setup>,
    pub macros: Vec<Macro>,
    /// One entry per effect, so each effect keeps its own colour and speed.
    pub lighting: Vec<Lighting>,
    pub effect: u8,
    pub macros_written_once: bool,
    /// The macros last saved to the keyboard, which can't be read back: edits are pending until they match.
    pub macros_on_keyboard: Vec<Macro>,
}

impl Default for State {
    fn default() -> Self {
        State {
            setups: vec![],
            macros: vec![],
            lighting: (0..EFFECTS.len() as u8).map(Lighting::default_for).collect(),
            effect: 0,
            macros_written_once: false,
            macros_on_keyboard: vec![],
        }
    }
}

/// Both key layers plus the macros their keys point at, as raw 4-byte slots.
#[derive(Serialize, Deserialize, Clone)]
pub struct Setup {
    pub name: String,
    pub main: Vec<[u8; 4]>,
    pub fn_: Vec<[u8; 4]>,
    pub macros: Vec<Macro>,
}

impl Setup {
    pub fn new(name: String, main: &Layer, fn_: &Layer, macros: Vec<Macro>) -> Setup {
        let slots = |l: &Layer| l.0.iter().map(|a| a.encode()).collect();
        Setup { name, main: slots(main), fn_: slots(fn_), macros }
    }

    pub fn layer(&self, id: LayerId) -> Layer {
        let slots = match id {
            LayerId::Main => &self.main,
            LayerId::Fn => &self.fn_,
        };
        Layer(std::array::from_fn(|i| Action::decode(slots[i])))
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("nd75")
}

/// Never fails: a missing file gives defaults, an unreadable one is kept aside as state.json.bad.
pub fn load(dir: &Path) -> State {
    let path = dir.join("state.json");
    let Ok(text) = fs::read_to_string(&path) else { return State::default() };
    match serde_json::from_str::<State>(&text) {
        Ok(mut s) if s.setups.iter().all(|x| x.main.len() == 144 && x.fn_.len() == 144) => {
            // A hand-edited or older file may have the wrong number of effects.
            s.lighting.truncate(EFFECTS.len());
            for i in s.lighting.len()..EFFECTS.len() {
                s.lighting.push(Lighting::default_for(i as u8));
            }
            if s.effect as usize >= EFFECTS.len() {
                s.effect = 0;
            }
            s
        }
        _ => {
            let _ = fs::rename(&path, dir.join("state.json.bad"));
            State::default()
        }
    }
}

pub fn save(dir: &Path, s: &State) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join("state.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(s)?)?;
    fs::rename(tmp, dir.join("state.json"))
}

pub fn export_setup(path: &Path, setup: &Setup) -> io::Result<()> {
    fs::write(path, serde_json::to_string_pretty(setup)?)
}

pub fn import_setup(path: &Path) -> Result<Setup, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let s: Setup = serde_json::from_str(&text).map_err(|_| "This isn't an ND75 setup file.".to_string())?;
    if s.main.len() != 144 || s.fn_.len() != 144 {
        return Err("This setup file is damaged: a layer doesn't have 144 slots.".into());
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::lighting::Lighting;
    use crate::proto::Action;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nd75-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn missing_state_gives_defaults() {
        let s = load(&temp("missing"));
        assert_eq!(s.lighting.len(), 20);
        for (i, l) in s.lighting.iter().enumerate() {
            assert_eq!(*l, Lighting::default_for(i as u8));
        }
        assert!(s.setups.is_empty() && s.macros.is_empty() && !s.macros_written_once);
    }

    #[test]
    fn state_roundtrip() {
        let dir = temp("roundtrip");
        let mut s = State::default();
        let mut main = Layer::defaults();
        main.0[1] = Action::Key { mods: 1, usage: 6 };
        s.setups.push(Setup::new("Work".into(), &main, &Layer::defaults(), vec![]));
        s.effect = 7;
        s.macros_written_once = true;
        save(&dir, &s).unwrap();
        let back = load(&dir);
        assert_eq!(back.setups[0].name, "Work");
        assert_eq!(back.setups[0].layer(LayerId::Main), main);
        assert_eq!((back.effect, back.macros_written_once), (7, true));
        assert!(!dir.join("state.json.tmp").exists());
    }

    #[test]
    fn corrupt_state_is_kept_aside() {
        let dir = temp("corrupt");
        fs::write(dir.join("state.json"), "{not json").unwrap();
        let s = load(&dir);
        assert_eq!(s.lighting.len(), 20);
        assert_eq!(fs::read_to_string(dir.join("state.json.bad")).unwrap(), "{not json");
    }

    #[test]
    fn import_rejects_wrong_length() {
        let dir = temp("import");
        let good = Setup::new("Ok".into(), &Layer::defaults(), &Layer::defaults(), vec![]);
        export_setup(&dir.join("ok.json"), &good).unwrap();
        assert_eq!(import_setup(&dir.join("ok.json")).unwrap().name, "Ok");
        let mut bad = good.clone();
        bad.main.pop();
        fs::write(dir.join("bad.json"), serde_json::to_string(&bad).unwrap()).unwrap();
        assert!(import_setup(&dir.join("bad.json")).is_err());
        fs::write(dir.join("junk.json"), "hello").unwrap();
        assert!(import_setup(&dir.join("junk.json")).is_err());
    }
}
