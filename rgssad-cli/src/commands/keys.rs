use anyhow::Context;
use serde::de::Error as _;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::Serializer;
use std::collections::BTreeMap;
use std::path::Path;

/// The name of the key file.
pub const KEYS_FILE_NAME: &str = ".rgssad-keys.json";

/// A key that is stored as a hex string.
#[derive(Debug, Copy, Clone, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct HexKey(pub u32);

impl HexKey {
    fn from_hex(input: &str) -> anyhow::Result<Self> {
        let digits = input
            .strip_prefix("0x")
            .or_else(|| input.strip_prefix("0X"))
            .context("Missing hex prefix")?;

        let value = u32::from_str_radix(digits, 16)?;

        Ok(Self(value))
    }
}

impl Serialize for HexKey {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&format!("0x{:X}", self.0))
    }
}

impl<'de> Deserialize<'de> for HexKey {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let input = String::deserialize(deserializer)?;
        Self::from_hex(&input).map_err(D::Error::custom)
    }
}

/// Archive encryption keys.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct KeysFile {
    /// The archive's global key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_key: Option<HexKey>,

    /// The per-file keys, keyed by the file name stored in the archive.
    #[serde(default)]
    pub file_keys: BTreeMap<String, HexKey>,
}

impl KeysFile {
    pub fn load(path: &Path) -> anyhow::Result<Option<Self>> {
        let data = match std::fs::read(path) {
            Ok(data) => data,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("Failed to read \"{}\"", path.display()));
            }
        };

        let parsed = serde_json::from_slice(&data)
            .with_context(|| format!("Failed to parse \"{}\"", path.display()))?;

        Ok(Some(parsed))
    }

    /// Save the keys to a path, overwriting any existing file.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let temp_path = path.with_added_extension("temp");

        let data = serde_json::to_vec_pretty(self).context("Failed to serialize keys")?;

        std::fs::write(&temp_path, data)
            .with_context(|| format!("Failed to write \"{}\"", path.display()))?;
        std::fs::rename(temp_path, path)?;

        Ok(())
    }
}
