//! App-level recipe library I/O; names use the shared editable dialog.
use crate::{
    dialog_ui::{Answer, Client, Kind, Ticket},
    publication::Settings,
    publication_styles::{self, Catalog},
};
use std::{path::PathBuf, sync::mpsc};
pub(crate) struct Done {
    pub catalog: Catalog,
    pub saved: Option<String>,
}
pub(crate) struct Controller {
    directory: Result<PathBuf, String>,
    client: Client,
    wake: crate::Wake,
    name: Option<(Settings, Ticket)>,
    worker: Option<mpsc::Receiver<Result<Done, String>>>,
}
impl Controller {
    pub fn new(client: Client, wake: crate::Wake) -> Self {
        Self {
            directory: publication_styles::default_directory(),
            client,
            wake,
            name: None,
            worker: None,
        }
    }
    pub fn refresh(&mut self) -> Result<(), String> {
        if self.name.is_some() || self.worker.is_some() {
            return Ok(());
        }
        self.spawn(None)
    }
    pub fn save(&mut self, settings: Settings, name: String) -> Result<(), String> {
        if self.name.is_some() || self.worker.is_some() {
            return Err("Бібліотека композицій зайнята; спробуйте ще раз".into());
        }
        let ticket = self.client.request(Kind::CompositionName { value: name })?;
        self.name = Some((settings, ticket));
        Ok(())
    }
    fn spawn(&mut self, save: Option<(String, Settings)>) -> Result<(), String> {
        let directory = self.directory.clone()?;
        let wake = self.wake.clone();
        let (send, receive) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("publication-styles".into())
            .spawn(move || {
                let result = (|| {
                    let saved = save
                        .map(|(name, settings)| {
                            publication_styles::save(&directory, &name, settings, true)
                                .map(|s| s.name)
                        })
                        .transpose()?;
                    Ok(Done {
                        catalog: publication_styles::list(&directory)?,
                        saved,
                    })
                })();
                let _ = send.send(result);
                wake();
            })
            .map_err(|e| e.to_string())?;
        self.worker = Some(receive);
        Ok(())
    }
    pub fn poll(&mut self) -> Option<Result<Done, String>> {
        if let Some(answer) = self.name.as_ref().and_then(|(_, t)| t.poll()) {
            let (settings, _) = self.name.take()?;
            if let Answer::Text(name) = answer {
                if let Err(error) = self.spawn(Some((name, settings))) {
                    return Some(Err(error));
                }
            }
        }
        match self.worker.as_ref()?.try_recv() {
            Ok(result) => {
                self.worker = None;
                Some(result)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.worker = None;
                Some(Err("Обробку композицій зупинено".into()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_captures_the_recipe_and_cancellation_creates_no_file() {
        let wake: crate::Wake = std::sync::Arc::new(|| {});
        let (client, mut dialogs) = crate::dialog_ui::channel(wake.clone());
        let mut controller = Controller::new(client, wake);
        let dir = std::env::temp_dir().join(format!(
            "suviy-style-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        controller.directory = Ok(dir.clone());
        let recipe = publication_styles::builtins()[2].settings;
        controller.save(recipe, "Мій щоденник".into()).unwrap();
        dialogs.poll();
        dialogs.cancel();
        assert!(controller.poll().is_none());
        assert!(!dir.exists());
        controller.save(recipe, "Мій щоденник".into()).unwrap();
        assert!(controller
            .save(Settings::default(), "Other".into())
            .is_err());
        dialogs.poll();
        dialogs.accept();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let done = loop {
            if let Some(done) = controller.poll() {
                break done.unwrap();
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert_eq!(done.saved.as_deref(), Some("Мій щоденник"));
        let custom = done.catalog.styles.iter().find(|s| !s.builtin).unwrap();
        assert_eq!(custom.settings, recipe);
        assert_eq!(
            publication_styles::resolve(&dir, &custom.id).unwrap(),
            recipe
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
