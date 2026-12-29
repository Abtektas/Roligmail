//! Who makes translations and summaries: macOS, or a model of a server on
//! this computer. No text leaves the computer.

use crate::local_model::LocalModel;
use crate::render::Translate;
use crate::summary::{self, Model, Summarize};
use crate::translate::{self, Availability, Cancel};
use crate::{Result, language};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provider {
    /// Answers "unsupported" on another system than macOS.
    System,
    Local(LocalModel),
}

/// Kept with a translation and a summary: another model makes them again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Maker(u32);

impl Maker {
    /// `version` is that of our own prompt. The model of macOS adds nothing to
    /// it, so what older builds kept stays in use.
    pub(crate) fn version(self, version: u32) -> i64 {
        // 31 bits: the database has signed numbers.
        i64::from(self.0 >> 1) << 32 | i64::from(version)
    }
}

impl Provider {
    pub fn maker(&self) -> Maker {
        match self {
            Provider::System => Maker::default(),
            Provider::Local(model) => {
                let hash = Sha256::digest(model.name().as_bytes());
                Maker(u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]))
            }
        }
    }

    /// Whether there is a model for summaries now. May wait for the server.
    pub fn model(&self) -> Model {
        match self {
            Provider::System => summary::model(),
            Provider::Local(model) if model.is_ready() => Model::Ready,
            Provider::Local(_) => Model::Unsupported,
        }
    }

    /// Whether [`Self::model`] is probably ready, at once.
    pub fn expects_model(&self) -> bool {
        match self {
            Provider::System => summary::model() == Model::Ready,
            Provider::Local(model) => model.was_ready(),
        }
    }

    /// Whether a mail can be translated now. May wait: not for the main thread.
    pub fn availability(&self, source: &str, target: &str) -> Result<Availability> {
        match self {
            Provider::System => translate::availability(source, target),
            Provider::Local(model) => {
                let known = language::name(source).is_some() && language::name(target).is_some();
                Ok(if known && model.is_ready() {
                    Availability::Installed
                } else {
                    Availability::Unsupported
                })
            }
        }
    }

    /// Translates until `cancel`. Blocks: call it from a worker thread.
    pub fn translator<'a>(
        &'a self,
        source: &'a str,
        target: &'a str,
        cancel: &'a Cancel,
    ) -> Box<Translate<'a>> {
        match self {
            Provider::System => Box::new(translate::with_macos(source, target, cancel)),
            Provider::Local(model) => {
                Box::new(move |texts| model.translate(texts, source, target, cancel))
            }
        }
    }

    /// Summarises until `cancel`. Blocks: call it from a worker thread.
    pub fn summarizer<'a>(&'a self, cancel: &'a Cancel) -> Box<Summarize<'a>> {
        match self {
            Provider::System => Box::new(summary::with_macos(cancel)),
            Provider::Local(model) => Box::new(move |request| model.summarize(request, cancel)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_model::{DEFAULT_ADDRESS, Server};

    #[test]
    fn each_model_has_its_own_versions() {
        let local = |name: &str| {
            let server = Server::new(DEFAULT_ADDRESS).unwrap();
            Provider::Local(LocalModel::new(server, name)).maker()
        };
        assert_eq!(Provider::System.maker().version(7), 7);
        assert_eq!(local("a").version(7), local("a").version(7));
        assert_ne!(local("a").version(7), local("b").version(7));
        assert_ne!(local("a").version(7), local("a").version(8));
        assert!(local("a").version(7) > i64::from(u32::MAX));
    }
}
