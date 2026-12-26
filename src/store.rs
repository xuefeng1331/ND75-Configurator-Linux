//! What the app remembers between runs: saved setups, macros, the lighting and the picture last sent.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::picture::Crop;
use crate::proto::lighting::{EFFECTS, Lighting};
use crate::proto::macros::Macro;
use crate::proto::{Action, Layer, LayerId};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct State {
    pub setups: Vec<Setup>,
    pub macros: Vec<Macro>,
    /// One entry per effect. Each keeps its own colour and speed until the app closes; after that only `effect` does.
    pub lighting: Vec<Lighting>,
    pub effect: u8,
    pub macros_written_once: bool,
    /// The macros last saved to the keyboard, which can't be read back: edits are pending until they match.
    pub macros_on_keyboard: Vec<Macro>,
    /// A macro write failed partway, so the keyboard may hold half of it: the macros count as unsaved
    /// until the next successful write.
    pub macros_unknown: bool,
    /// The picture last sent to the keyboard, which can't be read back.
    pub picture: Option<Sent>,
}

/// What goes with the copy in `picture_file`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Sent {
    pub name: String,
    pub crop: Crop,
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
            macros_unknown: false,
            picture: None,
        }
    }
}

/// Both key layers plus the macros their keys point at, as raw 4-byte slots.
#[derive(Serialize, Deserialize, Clone, Debug)]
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

/// Never fails: a missing file gives defaults. Any other problem keeps the file aside under a name not
/// yet taken (state.json.bad, state.json.bad.2, …), so the next save can't overwrite it, and says where.
pub fn load(dir: &Path) -> (State, Option<PathBuf>) {
    let path = dir.join("state.json");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (State::default(), None),
        Err(_) => String::new(), // not text, or unreadable: kept aside below
    };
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
            for i in (0..EFFECTS.len()).filter(|&i| i != s.effect as usize) {
                s.lighting[i] = Lighting::default_for(i as u8);
            }
            (s, None)
        }
        _ => (State::default(), keep_aside(dir, &path)),
    }
}

fn keep_aside(dir: &Path, path: &Path) -> Option<PathBuf> {
    let name = |n: u32| if n == 1 { "state.json.bad".to_string() } else { format!("state.json.bad.{n}") };
    let free = (1..).map(|n| dir.join(name(n))).find(|p| !p.exists())?;
    fs::rename(path, &free).ok()?;
    Some(free)
}

pub fn save(dir: &Path, s: &State) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join("state.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(s)?)?;
    fs::rename(tmp, dir.join("state.json"))
}

/// The app's own copy of the picture last sent: the file that was chosen may move or change.
pub fn picture_file(dir: &Path) -> PathBuf {
    dir.join("screen-picture")
}

/// Copies a picture that is about to be sent.
pub fn copy_picture(dir: &Path, from: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join("screen-picture.tmp");
    let _ = fs::remove_file(&tmp); // one left by a crash may be read-only, as its original was
    fs::copy(from, tmp).map(|_| ())
}

/// Makes that copy the picture last sent, or drops it if the picture didn't arrive.
pub fn keep_picture(dir: &Path, arrived: bool) -> io::Result<()> {
    let tmp = dir.join("screen-picture.tmp");
    if arrived { fs::rename(tmp, picture_file(dir)) } else { fs::remove_file(tmp) }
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
    for (slots, layer) in [(&s.main, "main layer"), (&s.fn_, "Fn layer")] {
        for k in crate::proto::KEYS.iter().filter(|k| k.changeable()) {
            if !known(Action::decode(slots[k.index()]), s.macros.len()) {
                return Err(format!("This setup file gives the {} key on the {layer} a setting this app doesn't know.", k.legend));
            }
        }
    }
    // The keyboard's macro area has room for 100 addresses, and each macro for MAX_EVENTS events.
    if s.macros.len() > 100 || s.macros.iter().any(|m| m.events.len() > crate::proto::macros::MAX_EVENTS) {
        return Err("This setup file has more macros or key events than the keyboard can hold.".into());
    }
    Ok(s)
}

/// Whether the app could have put this action on a key itself.
fn known(a: Action, macros: usize) -> bool {
    match a {
        Action::Default | Action::Key { .. } | Action::Media(_) => true,
        Action::Mouse { kind, value } => crate::proto::codes::MOUSE.iter().any(|m| (m.0, m.1) == (kind, value)),
        Action::Macro { index, mode, .. } => (index as usize) < macros && mode <= 4,
        Action::Raw(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_refuses_settings_the_app_does_not_know() {
        use crate::proto::KEYS;
        let dir = std::env::temp_dir().join(format!("nd75-import-unknown-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let esc = KEYS.iter().find(|k| k.id == "esc").unwrap().index();
        let bad = [
            Action::Raw([0xEE, 1, 2, 3]),
            Action::Mouse { kind: 9, value: 9 },
            Action::Macro { index: 0, mode: 0, count: 0 }, // the file holds no macros
        ];
        for (i, a) in bad.into_iter().enumerate() {
            let mut main = Layer::defaults();
            main.0[esc] = a;
            let path = dir.join(format!("bad{i}.json"));
            export_setup(&path, &Setup::new("Bad".into(), &main, &Layer::defaults(), vec![])).unwrap();
            assert!(import_setup(&path).is_err(), "{a:?} was accepted");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn import_refuses_more_events_than_the_keyboard_holds() {
        use crate::proto::macros::{MAX_EVENTS, Macro, MacroEvent};
        let dir = std::env::temp_dir().join(format!("nd75-import-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.json");
        let ev = MacroEvent { usage: 4, down: true, delay_ms: 10 };
        let big = Macro { name: "big".into(), events: vec![ev; MAX_EVENTS + 1], mode: 0, count: 0, even: None };
        export_setup(&path, &Setup::new("Big".into(), &Layer::defaults(), &Layer::defaults(), vec![big])).unwrap();
        assert!(import_setup(&path).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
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
        let (s, kept) = load(&temp("missing"));
        assert_eq!(kept, None);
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
        let (back, _) = load(&dir);
        assert_eq!(back.setups[0].name, "Work");
        assert_eq!(back.setups[0].layer(LayerId::Main), main);
        assert_eq!((back.effect, back.macros_written_once), (7, true));
        assert!(!dir.join("state.json.tmp").exists());
    }

    #[test]
    fn only_the_last_effect_keeps_its_settings() {
        let dir = temp("last-effect");
        let mut s = State::default();
        for l in &mut s.lighting {
            (l.rgb, l.brightness) = ([1, 2, 3], 1);
        }
        s.effect = 7;
        save(&dir, &s).unwrap();
        let (back, _) = load(&dir);
        assert_eq!(back.lighting[7], s.lighting[7]);
        for i in (0..EFFECTS.len()).filter(|&i| i != 7) {
            assert_eq!(back.lighting[i], Lighting::default_for(i as u8), "effect {i}");
        }
    }

    #[test]
    fn corrupt_state_is_kept_aside() {
        let dir = temp("corrupt");
        fs::write(dir.join("state.json"), "{not json").unwrap();
        let (s, kept) = load(&dir);
        assert_eq!(s.lighting.len(), 20);
        assert_eq!(fs::read_to_string(dir.join("state.json.bad")).unwrap(), "{not json");
        assert_eq!(kept, Some(dir.join("state.json.bad")));
    }

    #[test]
    fn a_state_file_that_is_not_text_is_kept_aside_too() {
        let dir = temp("not-text");
        fs::write(dir.join("state.json"), [0xFF, 0xFE, 0x00, 0x9F]).unwrap();
        let (_, kept) = load(&dir);
        assert_eq!(fs::read(dir.join("state.json.bad")).unwrap(), [0xFF, 0xFE, 0x00, 0x9F]);
        assert_eq!(kept, Some(dir.join("state.json.bad")));
    }

    #[test]
    fn a_second_bad_state_file_does_not_replace_the_first() {
        let dir = temp("bad-twice");
        fs::write(dir.join("state.json.bad"), "first").unwrap();
        fs::write(dir.join("state.json"), "second").unwrap();
        let (_, kept) = load(&dir);
        assert_eq!(fs::read_to_string(dir.join("state.json.bad")).unwrap(), "first");
        assert_eq!(fs::read_to_string(kept.unwrap()).unwrap(), "second");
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
