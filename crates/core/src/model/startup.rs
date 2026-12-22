//! Explicit consent for one provider at a time. Cloud consent is bound to the
//! encrypted file, so replacing a key never inherits an old opt-in.
use super::write_json;
use crate::deepseek::Cloud;
use campfire_protocol::{
    credential,
    model::{Settings, Startup},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "lowercase", deny_unknown_fields)]
enum Choice {
    Deepseek { binding: [u8; 32] },
    Ollama { model: String },
}

pub fn local_model(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && !name.to_ascii_lowercase().contains("cloud")
        && !credential::looks_like_key(name)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-./:".contains(&b))
}

#[derive(Default)]
pub struct Preferences {
    file: Option<PathBuf>,
    pub info: Settings,
}

impl Preferences {
    pub fn attach(&mut self, dir: &Path, cloud: &mut Cloud, model: &mut String) {
        let file = dir.join("model-startup-v1.json");
        self.file = Some(file.clone());
        // Revoke marker guards against an older file which could not be removed.
        if file.with_extension("blocked").try_exists().unwrap_or(true) {
            self.info.save_error = true;
            return;
        }
        let pref = match fs::File::open(&file) {
            Ok(input) => serde_json::from_reader::<_, Choice>(input.take(4096)).ok(),
            Err(e) if e.kind() == ErrorKind::NotFound => return,
            Err(_) => None,
        };
        match pref {
            Some(Choice::Deepseek { binding }) if cloud.restore(binding) => {
                model.clear();
                self.info.startup = Startup::Deepseek;
            }
            Some(Choice::Ollama { model: name }) if local_model(&name) => {
                *model = name;
                self.info.startup = Startup::Ollama;
            }
            _ => {
                self.off();
                self.info.save_error = true;
            }
        }
    }
    pub fn off(&mut self) {
        self.info = Settings::default();
        let Some(file) = self.file.as_ref() else {
            return;
        };
        let blocked = file.with_extension("blocked");
        if !remove(file) {
            // A read-only settings file must not silently enable a previous cloud key.
            let _ = fs::write(blocked, b"off");
            self.info.save_error = true;
        } else if !remove(&blocked) {
            self.info.save_error = true;
        }
    }
    pub fn choose(&mut self, next: Startup, cloud: &Cloud, model: &str) {
        let pref = match next {
            Startup::Off => return self.off(),
            Startup::Deepseek if cloud.enabled => {
                let Some(binding) = cloud.binding() else {
                    self.off();
                    self.info.save_error = true;
                    return;
                };
                Choice::Deepseek { binding }
            }
            Startup::Ollama if !cloud.enabled && local_model(model) => Choice::Ollama {
                model: model.into(),
            },
            _ => return, // Stale request from another workbench; never change provider here.
        };
        self.off();
        if !self.info.save_error
            && self
                .file
                .as_ref()
                .is_some_and(|file| write_json(file, &pref).is_ok())
        {
            self.info.startup = next;
        } else {
            self.info.save_error = true;
        }
    }
}

fn remove(path: &Path) -> bool {
    match fs::remove_file(path) {
        Ok(()) => true,
        Err(e) => e.kind() == ErrorKind::NotFound,
    }
}
