use std::{
    borrow::Cow,
    collections::HashMap,
    fmt::{self, Write as _},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;

use crate::state::ModelPriceOverrideRecord;

use super::{
    Pricing, normalize,
    registry::{
        self, CachePrice, Price, bundled_generation, official_generation_and_hasher,
        parse_models_dev, snapshot,
    },
};

pub const CACHE_TTL_MS: u64 = 24 * 60 * 60 * 1000;
pub const MODELS_DEV_URL: &str = "https://models.dev/api.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

fn file_stamp_from_meta(meta: &fs::Metadata) -> FileStamp {
    FileStamp {
        len: meta.len(),
        modified: meta.modified().ok(),
        #[cfg(unix)]
        dev: std::os::unix::fs::MetadataExt::dev(meta),
        #[cfg(unix)]
        ino: std::os::unix::fs::MetadataExt::ino(meta),
    }
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    fs::metadata(path)
        .ok()
        .map(|meta| file_stamp_from_meta(&meta))
}

#[derive(Debug)]
pub struct PricingManager {
    published: Pricing,
    pending: Option<HashMap<String, Price>>,
    overrides: Vec<ModelPriceOverrideRecord>,
    path: PathBuf,
    cached_freshness: Option<(FileStamp, f64)>,
}

impl PricingManager {
    #[cfg(test)]
    pub fn load(home: &Path) -> Self {
        Self::load_with_overrides(home, Vec::new())
    }

    pub fn load_with_overrides(home: &Path, overrides: Vec<ModelPriceOverrideRecord>) -> Self {
        let path = crate::app_paths::root(home).join("models-dev-pricing.json");
        let (published, cached_freshness) =
            Pricing::load_with_overrides_and_freshness(home, &overrides);
        Self {
            published,
            pending: None,
            overrides,
            path,
            cached_freshness,
        }
    }

    pub(crate) fn current(&self) -> Pricing {
        self.published.clone()
    }

    pub(crate) fn current_ref(&self) -> &Pricing {
        &self.published
    }

    pub(crate) fn replace_overrides(
        &mut self,
        overrides: Vec<ModelPriceOverrideRecord>,
    ) -> Pricing {
        self.overrides = overrides;
        self.published = self.published.with_overrides(&self.overrides);
        self.published.clone()
    }

    pub(super) fn needs_refresh(&self) -> bool {
        if self.pending.is_some() {
            return false;
        }
        if let Some((cached_stamp, cached_ts)) = &self.cached_freshness
            && file_stamp(&self.path).as_ref() == Some(cached_stamp)
        {
            let now = now_ms();
            return !(cached_ts.is_finite()
                && *cached_ts <= now
                && now - *cached_ts < CACHE_TTL_MS as f64);
        }
        !is_cache_fresh(&self.path)
    }

    pub(crate) fn stage_remote(&mut self, data: &Value) -> bool {
        if self.pending.is_some() {
            return false;
        }
        self.stage_prices(parse_models_dev(data))
    }

    pub(crate) fn stage_prices(&mut self, remote: HashMap<String, Price>) -> bool {
        if self.pending.is_some() || remote.is_empty() {
            return false;
        }
        let mut prices = snapshot();
        prices.extend(remote);
        self.pending = Some(prices);
        true
    }

    pub(crate) fn publish_pending(&mut self) -> Result<bool> {
        let Some(official) = self.pending.take() else {
            return Ok(false);
        };
        let (official_gen, official_hasher) = official_generation_and_hasher(&official);
        let (timestamp, stamp) = write_cache(&self.path, &official, official_gen)?;
        let previous = self.published.generation();
        self.published = Pricing::from_official_with_hasher(
            official,
            official_gen,
            official_hasher,
            &self.overrides,
        );
        self.cached_freshness = stamp.map(|s| (s, timestamp));
        Ok(self.published.generation() != previous)
    }
}

pub(super) async fn fetch_remote(url: &str, timeout: Duration) -> Result<Vec<u8>> {
    Ok(reqwest::Client::builder()
        .timeout(timeout)
        .build()?
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?
        .to_vec())
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as f64
}

fn is_already_normalized(model: &str) -> bool {
    let trimmed = model.trim();
    trimmed.len() == model.len()
        && model
            .bytes()
            .all(|b| b.is_ascii() && !b.is_ascii_uppercase() && b != b'_')
}

fn data_checksum_hex(bytes: &[u8]) -> String {
    // Fast 128-bit non-cryptographic checksum to detect truncation or edits before trusting officialGeneration.
    const K1: u64 = 0x9e37_79b9_7f4a_7c15;
    const K2: u64 = 0xbf58_476d_1ce4_e5b9;
    const K3: u64 = 0x94d0_49bb_1331_11eb;
    let mut h1 = 0x243f_6a88_85a3_08d3_u64 ^ (bytes.len() as u64).wrapping_mul(K1);
    let mut h2 = 0x1319_8a2e_0370_7344_u64 ^ (bytes.len() as u64).wrapping_mul(K2);
    let mut chunks = bytes.chunks_exact(16);
    for chunk in &mut chunks {
        let a = u64::from_le_bytes(chunk[..8].try_into().unwrap());
        let b = u64::from_le_bytes(chunk[8..16].try_into().unwrap());
        h1 = (h1 ^ a.wrapping_mul(K1)).rotate_left(27).wrapping_mul(K2);
        h2 = (h2 ^ b.wrapping_mul(K2)).rotate_left(31).wrapping_mul(K3);
    }
    let rem = chunks.remainder();
    if rem.len() >= 8 {
        let a = u64::from_le_bytes(rem[..8].try_into().unwrap());
        h1 = (h1 ^ a.wrapping_mul(K1)).rotate_left(27).wrapping_mul(K2);
        let mut tail = [0u8; 8];
        tail[..rem.len() - 8].copy_from_slice(&rem[8..]);
        let b = u64::from_le_bytes(tail);
        h2 = (h2 ^ b.wrapping_mul(K2)).rotate_left(31).wrapping_mul(K3);
    } else if !rem.is_empty() {
        let mut tail = [0u8; 8];
        tail[..rem.len()].copy_from_slice(rem);
        let a = u64::from_le_bytes(tail);
        h1 = (h1 ^ a.wrapping_mul(K1)).rotate_left(27).wrapping_mul(K2);
    }
    let mix = |mut x: u64| {
        x ^= x >> 30;
        x = x.wrapping_mul(K2);
        x ^= x >> 27;
        x = x.wrapping_mul(K3);
        x ^ (x >> 31)
    };
    let a = mix(h1 ^ h2.rotate_left(17));
    let b = mix(h2 ^ a.rotate_left(29));
    let mut out = String::with_capacity(32);
    let _ = write!(out, "{a:016x}{b:016x}");
    out
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct FastHeader {
    timestamp: f64,
    official_generation: u64,
    snapshot_generation: u64,
    entry_count: usize,
    data_checksum: String,
}

fn try_fast_header(bytes: &[u8], now: f64, fresh: bool) -> Option<FastHeader> {
    if bytes.len() < 32 || bytes[0] != b'{' || !bytes.ends_with(b"}}") {
        return None;
    }
    const NEEDLE: &[u8] = b",\"data\":{";
    let prefix_limit = bytes.len().min(512);
    let pos = bytes[..prefix_limit]
        .windows(NEEDLE.len())
        .position(|window| window == NEEDLE)?;
    let mut header_bytes = Vec::with_capacity(pos + 1);
    header_bytes.extend_from_slice(&bytes[..pos]);
    header_bytes.push(b'}');
    let header: FastHeader = serde_json::from_slice(&header_bytes).ok()?;
    if !header.timestamp.is_finite()
        || header.timestamp > now
        || (fresh && now - header.timestamp >= CACHE_TTL_MS as f64)
        || header.entry_count == 0
        || header.official_generation == 0
        || header.snapshot_generation != bundled_generation()
    {
        return None;
    }
    let data_start = pos + b",\"data\":".len();
    let data_slice = &bytes[data_start..bytes.len() - 1];
    if data_checksum_hex(data_slice) != header.data_checksum {
        return None;
    }
    Some(header)
}

fn is_cache_fresh(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    is_cache_bytes_fresh(&bytes, now_ms())
}

struct OptF64(Option<f64>);

impl<'de> serde::Deserialize<'de> for OptF64 {
    fn deserialize<D: de::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        struct NumVisitor;
        impl<'de> Visitor<'de> for NumVisitor {
            type Value = OptF64;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional number")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
                Ok(OptF64(Some(v)))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
                Ok(OptF64(Some(v as f64)))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
                Ok(OptF64(Some(v as f64)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(OptF64(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> std::result::Result<Self::Value, E> {
                Ok(OptF64(None))
            }
            fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
                Ok(OptF64(None))
            }
            fn visit_none<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
                Ok(OptF64(None))
            }
            fn visit_seq<A: de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(OptF64(None))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(OptF64(None))
            }
        }
        deserializer.deserialize_any(NumVisitor)
    }
}

fn is_cache_bytes_fresh(bytes: &[u8], now: f64) -> bool {
    if try_fast_header(bytes, now, true).is_some() {
        return true;
    }

    struct DataHasValidPrice;

    impl<'de> DeserializeSeed<'de> for DataHasValidPrice {
        type Value = bool;
        fn deserialize<D: de::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> std::result::Result<bool, D::Error> {
            struct DataVisitor;
            impl<'de> Visitor<'de> for DataVisitor {
                type Value = bool;
                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("pricing data map")
                }
                fn visit_map<A: MapAccess<'de>>(
                    self,
                    mut map: A,
                ) -> std::result::Result<bool, A::Error> {
                    let mut found = false;
                    while map.next_key::<IgnoredAny>()?.is_some() {
                        if found {
                            let _: IgnoredAny = map.next_value()?;
                        } else if map.next_value::<CachePrice>()?.0.is_some() {
                            found = true;
                        }
                    }
                    Ok(found)
                }
            }
            deserializer.deserialize_map(DataVisitor)
        }
    }

    struct CacheFreshnessSeed {
        now: f64,
    }

    impl<'de> DeserializeSeed<'de> for CacheFreshnessSeed {
        type Value = bool;
        fn deserialize<D: de::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> std::result::Result<bool, D::Error> {
            struct RootVisitor {
                now: f64,
            }
            impl<'de> Visitor<'de> for RootVisitor {
                type Value = bool;
                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("pricing cache object")
                }
                fn visit_map<A: MapAccess<'de>>(
                    self,
                    mut map: A,
                ) -> std::result::Result<bool, A::Error> {
                    let mut timestamp_fresh = false;
                    let mut has_valid_price = false;
                    while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                        match key.as_ref() {
                            "timestamp" => {
                                let ts = map.next_value::<OptF64>()?.0;
                                let Some(timestamp) = ts else {
                                    return Err(de::Error::custom("invalid timestamp"));
                                };
                                if !timestamp.is_finite()
                                    || timestamp > self.now
                                    || self.now - timestamp >= CACHE_TTL_MS as f64
                                {
                                    // Abort before scanning the multi-MB data section when stale.
                                    return Err(de::Error::custom("stale cache"));
                                }
                                timestamp_fresh = true;
                            }
                            "data" => {
                                has_valid_price = map.next_value_seed(DataHasValidPrice)?;
                            }
                            _ => {
                                let _: IgnoredAny = map.next_value()?;
                            }
                        }
                    }
                    Ok(timestamp_fresh && has_valid_price)
                }
            }
            deserializer.deserialize_map(RootVisitor { now: self.now })
        }
    }

    let mut de = serde_json::Deserializer::from_slice(bytes);
    CacheFreshnessSeed { now }
        .deserialize(&mut de)
        .is_ok_and(|fresh| fresh && de.end().is_ok())
}

pub(super) enum LoadedCache {
    Lazy {
        bytes: Vec<u8>,
        official_generation: u64,
        timestamp: f64,
        stamp: Option<FileStamp>,
    },
    Parsed {
        prices: HashMap<String, Price>,
        timestamp: f64,
        stamp: Option<FileStamp>,
    },
}

struct PricesMapSeed<'a> {
    prices: &'a mut HashMap<String, Price>,
}

impl<'de> DeserializeSeed<'de> for PricesMapSeed<'_> {
    type Value = usize;
    fn deserialize<D: de::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<usize, D::Error> {
        struct DataVisitor<'a>(&'a mut HashMap<String, Price>);
        impl<'de> Visitor<'de> for DataVisitor<'_> {
            type Value = usize;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("pricing data map")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<usize, A::Error> {
                let mut valid = 0usize;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    if let Some(price) = map.next_value::<CachePrice>()?.0 {
                        let normalized = if is_already_normalized(key.as_ref()) {
                            key.into_owned()
                        } else {
                            normalize(key.as_ref())
                        };
                        self.0.insert(normalized, price);
                        valid += 1;
                    }
                }
                Ok(valid)
            }
        }
        deserializer.deserialize_map(DataVisitor(self.prices))
    }
}

fn parse_cache_bytes(
    bytes: &[u8],
    now: f64,
    fresh: bool,
    validate_timestamp: bool,
) -> Option<(HashMap<String, Price>, f64)> {
    struct CacheRootSeed {
        now: f64,
        fresh: bool,
        validate_timestamp: bool,
        capacity_hint: usize,
    }

    impl<'de> DeserializeSeed<'de> for CacheRootSeed {
        type Value = Option<(HashMap<String, Price>, f64)>;
        fn deserialize<D: de::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> std::result::Result<Self::Value, D::Error> {
            struct RootVisitor {
                now: f64,
                fresh: bool,
                validate_timestamp: bool,
                capacity_hint: usize,
            }
            impl<'de> Visitor<'de> for RootVisitor {
                type Value = Option<(HashMap<String, Price>, f64)>;
                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("pricing cache object")
                }
                fn visit_map<A: MapAccess<'de>>(
                    self,
                    mut map: A,
                ) -> std::result::Result<Self::Value, A::Error> {
                    let mut timestamp: Option<f64> = None;
                    let mut prices: Option<HashMap<String, Price>> = None;
                    let mut valid = 0usize;
                    while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                        match key.as_ref() {
                            "timestamp" => {
                                let ts = map.next_value::<OptF64>()?.0;
                                if self.validate_timestamp {
                                    let Some(ts) = ts else {
                                        return Err(de::Error::custom("invalid timestamp"));
                                    };
                                    if !ts.is_finite()
                                        || ts > self.now
                                        || (self.fresh && self.now - ts >= CACHE_TTL_MS as f64)
                                    {
                                        return Err(de::Error::custom("invalid cache timestamp"));
                                    }
                                    timestamp = Some(ts);
                                } else {
                                    timestamp = ts;
                                }
                            }
                            "data" => {
                                let mut map_prices = snapshot();
                                if self.capacity_hint > map_prices.len() {
                                    map_prices.reserve(self.capacity_hint - map_prices.len());
                                }
                                valid = map.next_value_seed(PricesMapSeed {
                                    prices: &mut map_prices,
                                })?;
                                prices = Some(map_prices);
                            }
                            _ => {
                                let _: IgnoredAny = map.next_value()?;
                            }
                        }
                    }
                    let ts = if self.validate_timestamp {
                        let Some(ts) = timestamp else {
                            return Ok(None);
                        };
                        ts
                    } else {
                        timestamp.unwrap_or(0.0)
                    };
                    if valid == 0 {
                        return Ok(None);
                    }
                    Ok(prices.map(|p| (p, ts)))
                }
            }
            deserializer.deserialize_map(RootVisitor {
                now: self.now,
                fresh: self.fresh,
                validate_timestamp: self.validate_timestamp,
                capacity_hint: self.capacity_hint,
            })
        }
    }

    let capacity_hint = bytes.len() / 260;
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let parsed = CacheRootSeed {
        now,
        fresh,
        validate_timestamp,
        capacity_hint,
    }
    .deserialize(&mut de)
    .ok()??;
    de.end().ok()?;
    Some(parsed)
}

pub(super) fn parse_verified_cache_prices(bytes: &[u8]) -> Option<HashMap<String, Price>> {
    parse_cache_bytes(bytes, 0.0, false, false).map(|(prices, _)| prices)
}

pub(super) fn load_cache_file(path: &Path, fresh: bool, allow_lazy: bool) -> Option<LoadedCache> {
    let mut file = fs::File::open(path).ok()?;
    let meta = file.metadata().ok();
    let stamp = meta.as_ref().map(file_stamp_from_meta);
    let mut bytes = Vec::with_capacity(meta.as_ref().map_or(0, |m| m.len() as usize));
    file.read_to_end(&mut bytes).ok()?;
    let now = now_ms();
    if let Some(header) = try_fast_header(&bytes, now, fresh) {
        if allow_lazy {
            return Some(LoadedCache::Lazy {
                bytes,
                official_generation: header.official_generation,
                timestamp: header.timestamp,
                stamp,
            });
        }
        if let Some(prices) = parse_verified_cache_prices(&bytes) {
            return Some(LoadedCache::Parsed {
                prices,
                timestamp: header.timestamp,
                stamp,
            });
        }
    }
    let (prices, timestamp) = parse_cache_bytes(&bytes, now, fresh, true)?;
    Some(LoadedCache::Parsed {
        prices,
        timestamp,
        stamp,
    })
}

#[cfg(test)]
pub(super) fn read_cache_prices(path: &Path, fresh: bool) -> Option<HashMap<String, Price>> {
    match load_cache_file(path, fresh, false)? {
        LoadedCache::Parsed { prices, .. } => Some(prices),
        LoadedCache::Lazy { bytes, .. } => parse_verified_cache_prices(&bytes),
    }
}

#[cfg(test)]
pub(super) fn read_cache(path: &Path, fresh: bool) -> Option<Pricing> {
    read_cache_prices(path, fresh).map(Pricing::from_prices)
}

fn write_cache(
    path: &Path,
    prices: &HashMap<String, Price>,
    official_generation: u64,
) -> Result<(f64, Option<FileStamp>)> {
    let directory = path.parent().context("pricing cache has no directory")?;
    fs::create_dir_all(directory)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(directory, fs::Permissions::from_mode(0o700))?;
    }
    let temporary = path.with_file_name(format!(
        "models-dev-pricing.json.{}.tmp",
        std::process::id()
    ));
    let timestamp_u64 = now_ms() as u64;
    let result = (|| -> Result<Option<FileStamp>> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        let mut entries: Vec<_> = prices.iter().collect();
        entries.sort_by_key(|(name, _)| *name);
        let mut data_payload = String::with_capacity(entries.len().saturating_mul(260) + 2);
        let mut ryu = ryu_js::Buffer::new();
        let mut can_embed_generation = !entries.is_empty();
        data_payload.push('{');
        for (index, (name, price)) in entries.iter().enumerate() {
            if can_embed_generation && (!is_already_normalized(name) || !price.is_cache_valid()) {
                can_embed_generation = false;
            }
            if index > 0 {
                data_payload.push(',');
            }
            data_payload.push_str(&serde_json::to_string(name)?);
            data_payload.push(':');
            price.write_json(&mut data_payload, &mut ryu);
        }
        data_payload.push('}');
        let mut header = String::with_capacity(224);
        if can_embed_generation {
            let checksum = data_checksum_hex(data_payload.as_bytes());
            let _ = write!(
                header,
                "{{\"timestamp\":{timestamp_u64},\"officialGeneration\":{official_generation},\"snapshotGeneration\":{},\"entryCount\":{},\"dataChecksum\":\"{checksum}\",\"data\":",
                registry::bundled_generation(),
                entries.len(),
            );
        } else {
            let _ = write!(header, "{{\"timestamp\":{timestamp_u64},\"data\":");
        }
        file.write_all(header.as_bytes())?;
        file.write_all(data_payload.as_bytes())?;
        file.write_all(b"}")?;
        file.sync_all()?;
        let stamp = file.metadata().ok().map(|meta| file_stamp_from_meta(&meta));
        drop(file);
        fs::rename(&temporary, path)?;
        Ok(stamp)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    Ok((timestamp_u64 as f64, result?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::MessageTokens, pricing::CostInput};
    use serde_json::json;

    #[test]
    fn long_context_tier_prices_the_whole_request_and_survives_restart() {
        let home = tempfile::tempdir().unwrap();
        let mut manager = PricingManager::load(home.path());
        assert!(
            manager.stage_remote(&json!({"openai":{"models":{"tiered-p4":{"cost":{
            "input":2,"output":8,"cache_read":0.5,"tiers":[
                {"input":9,"output":9,"tier":{"type":"context","size":400_000}},
                {"input":4,"output":12,"tier":{"type":"context","size":200_000}},
                {"input":99,"output":99,"tier":{"type":"output","size":1}}
            ]}}}}}))
        );
        manager.publish_pending().unwrap();
        let tokens = |input: f64| -> MessageTokens {
            serde_json::from_value(json!({"input":input,"output":10_000,"cache_read":100_000}))
                .unwrap()
        };
        let reloaded = Pricing::load(home.path());
        assert_eq!(reloaded.generation(), manager.current().generation());
        for pricing in [manager.current(), reloaded] {
            assert_eq!(
                pricing.estimate(Some("tiered-p4"), &tokens(200_000.0), 0.0),
                Some(0.33)
            );
            assert_eq!(
                pricing.estimate(Some("tiered-p4"), &tokens(300_000.0), 0.0),
                Some(0.97)
            );
        }
    }

    #[test]
    fn aggregate_inputs_keep_base_rates_through_repricing() {
        let home = tempfile::tempdir().unwrap();
        let mut manager = PricingManager::load(home.path());
        assert!(manager.stage_remote(&json!({"openai":{"models":{"tiered-p4":{"cost":{
            "input":2,"output":8,"tiers":[{"input":4,"output":12,"tier":{"type":"context","size":1000}}]
        }}}}})));
        manager.publish_pending().unwrap();
        let pricing = manager.current();
        let tokens: MessageTokens = serde_json::from_value(json!({"input":1_000_000})).unwrap();
        let mut inputs = Vec::new();
        assert_eq!(
            pricing.estimate_tracked(Some("tiered-p4"), &tokens, 0.0, &mut inputs),
            Some(4.0)
        );
        assert_eq!(
            pricing.estimate_aggregate_tracked(Some("tiered-p4"), &tokens, 0.0, &mut inputs),
            Some(2.0)
        );
        let stored = serde_json::to_string(&inputs).unwrap();
        assert_eq!(stored.matches("aggregate").count(), 1);
        let restored: Vec<CostInput> = serde_json::from_str(&stored).unwrap();
        let repriced: Vec<_> = restored
            .iter()
            .map(|input| pricing.estimate_input(input))
            .collect();
        assert_eq!(repriced, [Some(4.0), Some(2.0)]);
    }

    #[test]
    fn stale_prices_load_but_invalid_and_future_caches_do_not() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(".codesesh/models-dev-pricing.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let data = json!({"cache_model":{"inputCostPerToken":0.000001,"outputCostPerToken":0.000002,
            "cacheReadCostPerToken":-1,"cacheCreateCostPerToken":"bad"},
            "broken":{"inputCostPerToken":-1,"outputCostPerToken":2}});
        fs::write(
            &path,
            json!({"timestamp":now_ms() - CACHE_TTL_MS as f64,"data":data}).to_string(),
        )
        .unwrap();
        let stale = read_cache(&path, false).unwrap();
        assert!(read_cache(&path, true).is_none());
        let price = stale.resolve("cache-model").unwrap();
        assert_eq!(price.cache_read_cost_per_token, 0.000001 * 0.1);
        assert_eq!(price.cache_create_cost_per_token, 0.000001 * 1.25);
        assert!(stale.resolve("broken").is_none());
        fs::write(
            &path,
            json!({"timestamp":now_ms() - 23.0 * 60.0 * 60.0 * 1000.0,"data":data}).to_string(),
        )
        .unwrap();
        assert!(read_cache(&path, true).is_some());
        fs::write(
            &path,
            json!({"timestamp":now_ms()+100_000.0,"data":data}).to_string(),
        )
        .unwrap();
        assert!(read_cache(&path, false).is_none());
        fs::write(&path, json!({"timestamp":now_ms(),"data":{}}).to_string()).unwrap();
        assert!(read_cache(&path, false).is_none());
    }

    #[test]
    fn needs_refresh_matches_read_cache_freshness_without_full_parse() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(".codesesh/models-dev-pricing.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let manager = PricingManager::load(home.path());
        assert!(manager.needs_refresh());

        let valid_data = json!({
            "broken": {"inputCostPerToken": -1, "outputCostPerToken": 2},
            "ok_model": {"inputCostPerToken": 0.000001, "outputCostPerToken": 0.000002},
            "another": {"inputCostPerToken": 0.000003, "outputCostPerToken": 0.000004}
        });
        let fresh_ts = now_ms() - 60_000.0;
        let stale_ts = now_ms() - CACHE_TTL_MS as f64 - 1_000.0;
        let future_ts = now_ms() + 100_000.0;

        for payload in [
            json!({"timestamp": fresh_ts, "data": valid_data}).to_string(),
            json!({"data": valid_data, "timestamp": fresh_ts}).to_string(),
            json!({"timestamp": stale_ts, "data": valid_data}).to_string(),
            json!({"timestamp": future_ts, "data": valid_data}).to_string(),
            json!({"timestamp": fresh_ts, "data": {}}).to_string(),
            json!({"timestamp": fresh_ts, "data": {"broken": {"inputCostPerToken": -1}}}).to_string(),
            json!({"timestamp": "bad", "data": valid_data}).to_string(),
            "{\"timestamp\": 1, \"data\": {\"ok_model\": {\"inputCostPerToken\":1,\"outputCostPerToken\":2}}, \"broken\": ".into(),
        ] {
            fs::write(&path, &payload).unwrap();
            assert_eq!(
                manager.needs_refresh(),
                read_cache(&path, true).is_none(),
                "mismatch for payload: {payload}"
            );
        }
    }

    #[test]
    fn persisted_official_generation_loads_lazily_and_handles_legacy_tamper_and_overrides() {
        use crate::wire::{PricingOverrideKind, PricingRatePerMillion};

        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(".codesesh/models-dev-pricing.json");
        let mut manager = PricingManager::load(home.path());
        assert!(manager.stage_remote(&json!({
            "openai": {
                "models": {
                    "alpha-model": { "cost": { "input": 3.0, "output": 12.0, "cache_read": 0.3 } },
                    "beta-model": { "cost": { "input": 1.0, "output": 4.0 } }
                }
            }
        })));
        assert!(manager.publish_pending().unwrap());
        let expected_gen = manager.current().generation();

        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"officialGeneration\":"));
        assert!(written.contains("\"dataChecksum\":"));

        let reloaded = Pricing::load(home.path());
        assert_eq!(reloaded.generation(), expected_gen);
        assert_eq!(
            reloaded
                .resolve("alpha-model")
                .unwrap()
                .input_cost_per_token,
            3e-6
        );
        assert_eq!(reloaded.generation(), expected_gen);

        let fresh_manager = PricingManager::load(home.path());
        assert!(!fresh_manager.needs_refresh());
        assert_eq!(fresh_manager.current().generation(), expected_gen);

        let override_rec = ModelPriceOverrideRecord {
            model_key: "custom/model".into(),
            display_model: "custom/model".into(),
            kind: PricingOverrideKind::Manual,
            target_model: None,
            rates: Some(PricingRatePerMillion {
                input: 2.0,
                output: 8.0,
                cache_read: 0.2,
                cache_write: 2.5,
            }),
            acknowledged_official_hash: None,
            acknowledged_official_json: None,
            created_at: 1,
            updated_at: 1,
        };
        let eager_override =
            Pricing::load_with_overrides(home.path(), std::slice::from_ref(&override_rec));
        let lazy_then_override =
            Pricing::load(home.path()).with_overrides(std::slice::from_ref(&override_rec));
        assert_eq!(eager_override.generation(), lazy_then_override.generation());
        assert_ne!(eager_override.generation(), expected_gen);
        assert_eq!(
            lazy_then_override.with_overrides(&[]).generation(),
            expected_gen
        );

        let mut parsed: Value = serde_json::from_str(&written).unwrap();
        let obj = parsed.as_object_mut().unwrap();
        obj.remove("officialGeneration");
        obj.remove("snapshotGeneration");
        obj.remove("entryCount");
        obj.remove("dataChecksum");
        fs::write(&path, parsed.to_string()).unwrap();
        let legacy = Pricing::load(home.path());
        assert_eq!(legacy.generation(), expected_gen);
        assert_eq!(
            legacy.resolve("alpha-model").unwrap().input_cost_per_token,
            3e-6
        );

        let tampered = written.replace("0.000003", "0.000009");
        assert_ne!(tampered, written);
        fs::write(&path, &tampered).unwrap();
        let after_tamper = Pricing::load(home.path());
        assert_ne!(after_tamper.generation(), expected_gen);
        assert_eq!(
            after_tamper
                .resolve("alpha-model")
                .unwrap()
                .input_cost_per_token,
            9e-6
        );

        fs::write(&path, &written[..written.len() / 2]).unwrap();
        let corrupt = Pricing::load(home.path());
        assert_eq!(corrupt.generation(), Pricing::bundled().generation());
        assert!(corrupt.resolve("alpha-model").is_none());
    }
}
