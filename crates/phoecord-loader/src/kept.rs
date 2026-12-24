//! An entry of a cache file that several PhoeCord releases share (`locators.json`,
//! `structural-ready.json`): what this release reads of it, and the entry as it is in the file.
//! One that another release wrote in a shape this one does not know, or with fields it does not
//! know, goes back into the file as it was: the releases do not wipe each other's results.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kept<T> {
    raw: Value,
    read: Option<T>,
}

impl<T: Serialize> Kept<T> {
    /// An entry of this release; `None` when it cannot be written as JSON.
    pub(crate) fn new(entry: T) -> Option<Kept<T>> {
        Some(Kept {
            raw: serde_json::to_value(&entry).ok()?,
            read: Some(entry),
        })
    }
}

impl<T> Kept<T> {
    /// The entry, when this release can read it.
    pub(crate) fn read(&self) -> Option<&T> {
        self.read.as_ref()
    }

    /// Whether the entry in the file has these texts, readable or not.
    pub(crate) fn says(&self, fields: &[(&str, &str)]) -> bool {
        fields
            .iter()
            .all(|(name, value)| self.raw.get(name).and_then(Value::as_str) == Some(value))
    }
}

impl<T> Serialize for Kept<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.raw.serialize(s)
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Kept<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(d)?;
        let read = T::deserialize(&raw).ok();
        Ok(Kept { raw, read })
    }
}
