//! Colours of labels and folders. They are kept here only: IMAP does not tell
//! those of Gmail.

use crate::gmail::labels;
use crate::store::Store;
use crate::{CoreError, Result};
use std::collections::BTreeMap;

/// Where the colours of an account are kept, as JSON.
const KEY: &str = "label_colours";

/// The window knows how each looks in its light and dark theme.
pub const COLOURS: [&str; 8] = [
    "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink",
];

/// By the full name of the label.
pub fn list(store: &Store) -> Result<BTreeMap<String, String>> {
    let kept = store.kv_get(KEY)?;
    Ok(kept
        .and_then(|l| serde_json::from_str(&l).ok())
        .unwrap_or_default())
}

fn save(store: &mut Store, colours: &BTreeMap<String, String>) -> Result<()> {
    let list = serde_json::to_string(colours).map_err(|e| CoreError::Parse(e.to_string()))?;
    store.kv_set(KEY, &list)
}

/// `None` takes the colour away.
pub fn set(store: &mut Store, label: &str, colour: Option<&str>) -> Result<()> {
    let mut all = list(store)?;
    match colour {
        Some(c) if !COLOURS.contains(&c) => {
            return Err(CoreError::Refused("not a colour for a label".into()));
        }
        Some(c) => all.insert(label.into(), c.into()),
        None => all.remove(label),
    };
    save(store, &all)
}

/// Follows a label that got the name `to`, with those below it, or that was
/// deleted, with those `below` it.
pub(crate) fn follow_label(
    store: &mut Store,
    from: &str,
    to: Option<&str>,
    below: bool,
) -> Result<()> {
    let before = list(store)?;
    let renamed = |name: &str, to: &str| labels::renamed(name, from, to);
    let after: BTreeMap<String, String> = before
        .iter()
        .filter_map(|(name, colour)| {
            let name = match to {
                Some(to) => renamed(name, to).unwrap_or_else(|| name.clone()),
                None if name == from || (below && renamed(name, "").is_some()) => return None,
                None => name.clone(),
            };
            Some((name, colour.clone()))
        })
        .collect();
    match after == before {
        true => Ok(()),
        false => save(store, &after),
    }
}
