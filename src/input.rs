//! Bounded JSON parsing with duplicate-key rejection and exact number spelling.
use serde::Deserialize;
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

struct UniqueKeys;
impl<'de> Deserialize<'de> for UniqueKeys {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct KeysVisitor;
        impl<'de> Visitor<'de> for KeysVisitor {
            type Value = UniqueKeys;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("JSON without duplicate object keys")
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(UniqueKeys)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(UniqueKeys)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(UniqueKeys)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(UniqueKeys)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(UniqueKeys)
            }
            fn visit_string<E: de::Error>(self, _: String) -> Result<Self::Value, E> {
                Ok(UniqueKeys)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueKeys)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<UniqueKeys>()?.is_some() {}
                Ok(UniqueKeys)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut keys = HashSet::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !keys.insert(key) {
                        return Err(de::Error::custom(
                            "duplicate object key (ambiguous input rejected)",
                        ));
                    }
                    map.next_value::<UniqueKeys>()?;
                }
                Ok(UniqueKeys)
            }
        }
        d.deserialize_any(KeysVisitor)
    }
}

/// Reject JSON objects impersonating serde_json's arbitrary-precision sentinel.
/// This scans only quoted tokens followed by a colon; JSON grammar is validated
/// separately. Data values containing the same text are harmless and accepted.
fn reject_reserved_keys(text: &str) -> Result<(), String> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'"' {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        let mut escaped = false;
        while i < b.len() {
            if !escaped && b[i] == b'"' {
                break;
            }
            escaped = !escaped && b[i] == b'\\';
            i += 1;
        }
        if i == b.len() {
            break;
        }
        i += 1;
        let end = i;
        let mut next = i;
        while next < b.len() && b[next].is_ascii_whitespace() {
            next += 1;
        }
        if b.get(next) == Some(&b':') {
            let key: String = serde_json::from_str(&text[start..end])
                .map_err(|e| format!("invalid JSON key: {e}"))?;
            if key.starts_with("$serde_json::private::") {
                return Err("reserved parser object key is not supported".into());
            }
        }
    }
    Ok(())
}

pub fn parse_json(text: &str) -> Result<Value, String> {
    if text.len() > MAX_INPUT_BYTES {
        return Err("input exceeds the 16 MiB limit".into());
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    reject_reserved_keys(text)?;
    serde_json::from_str::<UniqueKeys>(text).map_err(|e| format!("invalid JSON: {e}"))?;
    serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))
}

/// A single '-' reads stdin. Both files and pipes have the same hard bound.
pub fn read_text(path: &Path) -> Result<String, String> {
    let mut data = Vec::new();
    if path == Path::new("-") {
        std::io::stdin()
            .lock()
            .take(MAX_INPUT_BYTES as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|e| format!("stdin: {e}"))?;
    } else {
        File::open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .take(MAX_INPUT_BYTES as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if data.len() > MAX_INPUT_BYTES {
        return Err("input exceeds the 16 MiB limit".into());
    }
    String::from_utf8(data).map_err(|_| "input is not UTF-8".into())
}
