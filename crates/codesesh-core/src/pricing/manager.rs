use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use serde_json::Value;

use crate::state::ModelPriceOverrideRecord;

use super::{
    Pricing, normalize,
    registry::{Price, parse_models_dev, snapshot},
};

pub const CACHE_TTL_MS: u64 = 24 * 60 * 60 * 1000;
pub const MODELS_DEV_URL: &str = "https://models.dev/api.json";

#[derive(Debug)]
pub struct PricingManager {
    published: Pricing,
    pending: Option<HashMap<String, Price>>,
    overrides: Vec<ModelPriceOverrideRecord>,
    path: PathBuf,
}

impl PricingManager {
    #[cfg(test)]
    pub fn load(home: &Path) -> Self {
        Self::load_with_overrides(home, Vec::new())
    }

    pub fn load_with_overrides(home: &Path, overrides: Vec<ModelPriceOverrideRecord>) -> Self {
        Self {
            published: Pricing::load_with_overrides(home, &overrides),
            pending: None,
            overrides,
            path: crate::app_paths::root(home).join("models-dev-pricing.json"),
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
        self.pending.is_none() && !is_cache_fresh(&self.path)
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
        write_cache(&self.path, &official)?;
        let previous = self.published.generation();
        self.published = Pricing::from_official_and_overrides(official, &self.overrides);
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

fn is_cache_fresh(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    is_cache_bytes_fresh(&bytes, now_ms())
}

fn is_cache_bytes_fresh(bytes: &[u8], now: f64) -> bool {
    use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, Visitor};
    use std::fmt;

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
                        } else {
                            let value: Value = map.next_value()?;
                            if Price::from_cache(&value).is_some() {
                                found = true;
                            }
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
                    while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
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

pub(super) fn read_cache_prices(path: &Path, fresh: bool) -> Option<HashMap<String, Price>> {
    let cache: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let timestamp = cache.get("timestamp")?.as_f64()?;
    let now = now_ms();
    if !timestamp.is_finite()
        || timestamp > now
        || (fresh && now - timestamp >= CACHE_TTL_MS as f64)
    {
        return None;
    }
    let data = cache.get("data")?.as_object()?;
    let mut prices = snapshot();
    let mut valid = 0;
    for (model, value) in data {
        if let Some(price) = Price::from_cache(value) {
            prices.insert(normalize(model), price);
            valid += 1;
        }
    }
    (valid > 0).then_some(prices)
}

#[cfg(test)]
pub(super) fn read_cache(path: &Path, fresh: bool) -> Option<Pricing> {
    read_cache_prices(path, fresh).map(Pricing::from_prices)
}

fn write_cache(path: &Path, prices: &HashMap<String, Price>) -> Result<()> {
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
    let result = (|| -> Result<()> {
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
        let mut payload = format!("{{\"timestamp\":{},\"data\":{{", now_ms() as u64);
        let mut entries: Vec<_> = prices.iter().collect();
        entries.sort_by_key(|(name, _)| *name);
        for (index, (name, price)) in entries.into_iter().enumerate() {
            if index > 0 {
                payload.push(',');
            }
            payload.push_str(&serde_json::to_string(name)?);
            payload.push(':');
            payload.push_str(&price.json());
        }
        payload.push_str("}}");
        file.write_all(payload.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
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
}
