use std::{borrow::Cow, collections::HashMap, fmt, sync::LazyLock};

use serde::{
    Deserialize, Serialize,
    de::{self, IgnoredAny, MapAccess, SeqAccess, Visitor},
};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::normalize;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    pub input_cost_per_token: f64,
    pub output_cost_per_token: f64,
    pub cache_create_cost_per_token: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_create_1h_cost_per_token: Option<f64>,
    pub cache_read_cost_per_token: f64,
    pub reasoning_cost_per_token: f64,
    pub web_search_cost_per_request: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_context: Option<Box<LongContext>>,
}

/// Rates billed for the whole request once its context exceeds `threshold` tokens.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct LongContext {
    pub threshold: f64,
    pub price: Price,
}

impl Price {
    pub fn billable(&self) -> bool {
        self.input_cost_per_token > 0.0
            || self.output_cost_per_token > 0.0
            || self.cache_create_cost_per_token > 0.0
            || self.cache_read_cost_per_token > 0.0
    }

    pub(super) fn is_cache_valid(&self) -> bool {
        let valid = |v: f64| v.is_finite() && v >= 0.0;
        valid(self.input_cost_per_token)
            && valid(self.output_cost_per_token)
            && valid(self.cache_create_cost_per_token)
            && valid(self.cache_read_cost_per_token)
            && valid(self.reasoning_cost_per_token)
            && valid(self.web_search_cost_per_request)
            && self.cache_create_1h_cost_per_token.is_none_or(valid)
            && self
                .long_context
                .as_ref()
                .is_none_or(|tier| valid(tier.threshold) && tier.price.is_cache_valid())
    }

    pub(super) fn write_json(&self, output: &mut String, buffer: &mut ryu_js::Buffer) {
        output.push('{');
        for (index, (name, value)) in [
            ("inputCostPerToken", self.input_cost_per_token),
            ("outputCostPerToken", self.output_cost_per_token),
            ("cacheCreateCostPerToken", self.cache_create_cost_per_token),
            ("cacheReadCostPerToken", self.cache_read_cost_per_token),
            ("reasoningCostPerToken", self.reasoning_cost_per_token),
            ("webSearchCostPerRequest", self.web_search_cost_per_request),
        ]
        .into_iter()
        .enumerate()
        {
            if index > 0 {
                output.push(',');
            }
            output.push('"');
            output.push_str(name);
            output.push_str("\":");
            output.push_str(if value.is_finite() {
                buffer.format(value)
            } else {
                "null"
            });
        }
        if let Some(rate) = self.cache_create_1h_cost_per_token {
            output.push_str(",\"cacheCreate1hCostPerToken\":");
            output.push_str(buffer.format(rate));
        }
        if let Some(tier) = &self.long_context {
            output.push_str(",\"longContext\":{\"threshold\":");
            output.push_str(buffer.format(tier.threshold));
            output.push_str(",\"price\":");
            tier.price.write_json(output, buffer);
            output.push('}');
        }
        output.push('}');
    }

    pub(super) fn json(&self) -> String {
        let mut buffer = ryu_js::Buffer::new();
        let mut output = String::with_capacity(224);
        self.write_json(&mut output, &mut buffer);
        output
    }
}

struct OptNonNegF64(Option<f64>);

impl<'de> Deserialize<'de> for OptNonNegF64 {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NumVisitor;
        impl<'de> Visitor<'de> for NumVisitor {
            type Value = OptNonNegF64;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional non-negative number")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(OptNonNegF64((v.is_finite() && v >= 0.0).then_some(v)))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(OptNonNegF64(Some(v as f64)))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(OptNonNegF64((v >= 0).then_some(v as f64)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(OptNonNegF64(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(OptNonNegF64(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptNonNegF64(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptNonNegF64(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(OptNonNegF64(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(OptNonNegF64(None))
            }
        }
        deserializer.deserialize_any(NumVisitor)
    }
}

struct CacheLongContext(Option<Box<LongContext>>);

impl<'de> Deserialize<'de> for CacheLongContext {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TierVisitor;
        impl<'de> Visitor<'de> for TierVisitor {
            type Value = CacheLongContext;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("long context pricing tier")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut threshold = None;
                let mut price = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "threshold" => threshold = map.next_value::<OptNonNegF64>()?.0,
                        "price" => price = map.next_value::<CachePrice>()?.0,
                        _ => {
                            let _: IgnoredAny = map.next_value()?;
                        }
                    }
                }
                Ok(CacheLongContext(threshold.zip(price).map(
                    |(threshold, price)| Box::new(LongContext { threshold, price }),
                )))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(CacheLongContext(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(CacheLongContext(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(CacheLongContext(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(CacheLongContext(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(CacheLongContext(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CacheLongContext(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CacheLongContext(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(CacheLongContext(None))
            }
        }
        deserializer.deserialize_any(TierVisitor)
    }
}

pub(super) struct CachePrice(pub(super) Option<Price>);

impl<'de> Deserialize<'de> for CachePrice {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PriceVisitor;
        impl<'de> Visitor<'de> for PriceVisitor {
            type Value = CachePrice;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("cached model price object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut input = None;
                let mut output = None;
                let mut cache_create = None;
                let mut cache_read = None;
                let mut reasoning = None;
                let mut web_search = None;
                let mut cache_create_1h = None;
                let mut long_context = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "inputCostPerToken" => input = map.next_value::<OptNonNegF64>()?.0,
                        "outputCostPerToken" => output = map.next_value::<OptNonNegF64>()?.0,
                        "cacheCreateCostPerToken" => {
                            cache_create = map.next_value::<OptNonNegF64>()?.0
                        }
                        "cacheReadCostPerToken" => cache_read = map.next_value::<OptNonNegF64>()?.0,
                        "reasoningCostPerToken" => reasoning = map.next_value::<OptNonNegF64>()?.0,
                        "webSearchCostPerRequest" => {
                            web_search = map.next_value::<OptNonNegF64>()?.0
                        }
                        "cacheCreate1hCostPerToken" => {
                            cache_create_1h = map.next_value::<OptNonNegF64>()?.0
                        }
                        "longContext" => long_context = map.next_value::<CacheLongContext>()?.0,
                        _ => {
                            let _: IgnoredAny = map.next_value()?;
                        }
                    }
                }
                let Some(input) = input else {
                    return Ok(CachePrice(None));
                };
                let Some(output) = output else {
                    return Ok(CachePrice(None));
                };
                Ok(CachePrice(Some(Price {
                    input_cost_per_token: input,
                    output_cost_per_token: output,
                    cache_create_cost_per_token: cache_create.unwrap_or(input * 1.25),
                    cache_read_cost_per_token: cache_read.unwrap_or(input * 0.1),
                    reasoning_cost_per_token: reasoning.unwrap_or(output),
                    web_search_cost_per_request: web_search.unwrap_or(0.01),
                    cache_create_1h_cost_per_token: cache_create_1h,
                    long_context,
                })))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(CachePrice(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(CachePrice(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(CachePrice(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(CachePrice(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(CachePrice(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CachePrice(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CachePrice(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(CachePrice(None))
            }
        }
        deserializer.deserialize_any(PriceVisitor)
    }
}

fn nonnegative(value: Option<&Value>) -> Option<f64> {
    value?
        .as_f64()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

static BUNDLED_SNAPSHOT: LazyLock<(HashMap<String, Price>, u64, Sha256)> = LazyLock::new(|| {
    let snapshot: serde_json::Map<String, Value> =
        serde_json::from_str(include_str!("data/snapshot.json")).expect("bundled pricing snapshot");
    let mut prices = HashMap::with_capacity(snapshot.len() * 2);
    for (model, values) in snapshot {
        let input = values[0].as_f64().unwrap_or(0.0);
        let output = values[1].as_f64().unwrap_or(0.0);
        let price = Price {
            input_cost_per_token: input,
            output_cost_per_token: output,
            cache_create_cost_per_token: nonnegative(values.get(2)).unwrap_or(input * 1.25),
            cache_read_cost_per_token: nonnegative(values.get(3)).unwrap_or(input * 0.1),
            reasoning_cost_per_token: nonnegative(values.get(4)).unwrap_or(output),
            web_search_cost_per_request: nonnegative(values.get(5)).unwrap_or(0.01),
            cache_create_1h_cost_per_token: None,
            long_context: None,
        };
        let model = normalize(&model);
        prices.insert(model.clone(), price.clone());
        if let Some((_, stripped)) = model.split_once('/') {
            prices.entry(stripped.to_owned()).or_insert(price);
        }
    }
    let (generation, hasher) = official_generation_and_hasher(&prices);
    (prices, generation, hasher)
});

pub(super) fn snapshot() -> HashMap<String, Price> {
    BUNDLED_SNAPSHOT.0.clone()
}

pub(super) fn bundled_generation() -> u64 {
    BUNDLED_SNAPSHOT.1
}

pub(super) fn bundled_hasher() -> Sha256 {
    BUNDLED_SNAPSHOT.2.clone()
}

fn cmp_utf16(left: &str, right: &str) -> std::cmp::Ordering {
    // ASCII UTF-8 byte order matches UTF-16 code unit order without decoding.
    if left.is_ascii() && right.is_ascii() {
        left.cmp(right)
    } else {
        left.encode_utf16().cmp(right.encode_utf16())
    }
}

pub(super) fn official_hasher(prices: &HashMap<String, Price>) -> Sha256 {
    let mut entries: Vec<_> = prices.iter().collect();
    entries.sort_by(|(left, _), (right, _)| cmp_utf16(left, right));
    let mut hash = Sha256::new();
    let mut chunk = String::with_capacity(64 * 1024);
    let mut ryu = ryu_js::Buffer::new();
    chunk.push_str("pricing-v2\n");
    for (name, price) in entries {
        chunk.push_str(name);
        chunk.push('\0');
        price.write_json(&mut chunk, &mut ryu);
        chunk.push('\n');
        if chunk.len() >= 60 * 1024 {
            hash.update(chunk.as_bytes());
            chunk.clear();
        }
    }
    if !chunk.is_empty() {
        hash.update(chunk.as_bytes());
    }
    hash
}

pub(super) fn finalize_generation(hash: Sha256) -> u64 {
    let digest = hash.finalize();
    let mut head = [0; 8];
    head[..7].copy_from_slice(&digest[..7]);
    (u64::from_be_bytes(head) >> 12).max(1)
}

pub(super) fn official_generation_and_hasher(prices: &HashMap<String, Price>) -> (u64, Sha256) {
    let hasher = official_hasher(prices);
    let generation = finalize_generation(hasher.clone());
    (generation, hasher)
}

pub(super) fn finalize_generation_with_overrides(
    mut hash: Sha256,
    overrides: &HashMap<String, super::ResolvedPrice>,
) -> u64 {
    if !overrides.is_empty() {
        let mut chunk = String::with_capacity(4096);
        let mut ryu = ryu_js::Buffer::new();
        chunk.push_str("--overrides--\n");
        let mut override_entries: Vec<_> = overrides.iter().collect();
        override_entries.sort_by(|(left, _), (right, _)| cmp_utf16(left, right));
        for (name, entry) in override_entries {
            chunk.push_str(name);
            chunk.push('\0');
            entry.price.write_json(&mut chunk, &mut ryu);
            chunk.push('\0');
            if let Some(target) = &entry.target_model {
                chunk.push_str(target);
            }
            chunk.push('\n');
        }
        hash.update(chunk.as_bytes());
    }
    finalize_generation(hash)
}

pub fn parse_models_dev(data: &Value) -> HashMap<String, Price> {
    const ORIGINAL: &[&str] = &[
        "anthropic",
        "openai",
        "google",
        "deepseek",
        "moonshotai",
        "minimax",
        "mistral",
        "xai",
        "cohere",
        "zai",
        "zhipuai",
        "alibaba",
        "meta",
        "stepfun",
    ];
    let Some(providers) = data.as_object() else {
        return HashMap::new();
    };
    let mut providers: Vec<_> = providers.iter().collect();
    providers.sort_by(|(left, _), (right, _)| {
        ORIGINAL
            .contains(&right.as_str())
            .cmp(&ORIGINAL.contains(&left.as_str()))
            .then_with(|| crate::locale::compare(left, right))
    });
    let mut qualified = HashMap::new();
    let mut aliases = HashMap::new();
    for (provider, value) in providers {
        let Some(models) = value.get("models").and_then(Value::as_object) else {
            continue;
        };
        for (model, value) in models {
            let Some(cost) = value.get("cost").and_then(Value::as_object) else {
                continue;
            };
            let Some(input) = nonnegative(cost.get("input")).map(|value| value / 1_000_000.0)
            else {
                continue;
            };
            let Some(output) = nonnegative(cost.get("output")).map(|value| value / 1_000_000.0)
            else {
                continue;
            };
            let mut price = Price {
                input_cost_per_token: input,
                output_cost_per_token: output,
                cache_create_cost_per_token: nonnegative(cost.get("cache_write"))
                    .map(|value| value / 1_000_000.0)
                    .unwrap_or(input),
                cache_read_cost_per_token: nonnegative(cost.get("cache_read"))
                    .map(|value| value / 1_000_000.0)
                    .unwrap_or(input),
                reasoning_cost_per_token: output,
                web_search_cost_per_request: 0.01,
                cache_create_1h_cost_per_token: None,
                long_context: None,
            };
            price.long_context = long_context(cost.get("tiers"), &price);
            qualified.insert(normalize(&format!("{provider}/{model}")), price.clone());
            aliases.entry(normalize(model)).or_insert(price);
        }
    }
    aliases.extend(qualified);
    aliases
}

fn long_context(tiers: Option<&Value>, base: &Price) -> Option<Box<LongContext>> {
    tiers?
        .as_array()?
        .iter()
        .filter(|tier| tier["tier"]["type"] == "context")
        .filter_map(|tier| {
            let threshold = tier["tier"]["size"].as_f64().filter(|size| *size > 0.0)?;
            let rate = |key: &str, fallback: f64| {
                nonnegative(tier.get(key)).map_or(fallback, |value| value / 1_000_000.0)
            };
            let output = rate("output", base.output_cost_per_token);
            Some(LongContext {
                threshold,
                price: Price {
                    input_cost_per_token: rate("input", base.input_cost_per_token),
                    output_cost_per_token: output,
                    cache_create_cost_per_token: rate(
                        "cache_write",
                        base.cache_create_cost_per_token,
                    ),
                    cache_read_cost_per_token: rate("cache_read", base.cache_read_cost_per_token),
                    reasoning_cost_per_token: output,
                    web_search_cost_per_request: base.web_search_cost_per_request,
                    cache_create_1h_cost_per_token: None,
                    long_context: None,
                },
            })
        })
        .min_by(|left, right| left.threshold.total_cmp(&right.threshold))
        .map(Box::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn original_providers_win_aliases_and_qualified_prices_remain_distinct() {
        let prices = parse_models_dev(&json!({
            "gateway":{"models":{"model":{"cost":{"input":1,"output":2}}}},
            "openai":{"models":{"model":{"cost":{"input":4,"output":8}},
                "free":{"cost":{"input":0,"output":0}},
                "invalid":{"cost":{"input":-1,"output":3}},
                "partial":{"cost":{"input":1}}}}
        }));
        assert_eq!(prices["model"].input_cost_per_token, 4e-6);
        assert_eq!(prices["gateway/model"].input_cost_per_token, 1e-6);
        assert_eq!(prices["model"].cache_read_cost_per_token, 4e-6);
        assert!(prices.contains_key("free"));
        assert!(!prices["free"].billable());
        assert!(!prices.contains_key("invalid"));
        assert!(!prices.contains_key("partial"));
        assert!(parse_models_dev(&json!([])).is_empty());
        assert!(
            !Price {
                input_cost_per_token: 0.0,
                output_cost_per_token: 0.0,
                cache_create_cost_per_token: 0.0,
                cache_read_cost_per_token: 0.0,
                reasoning_cost_per_token: 1.0,
                web_search_cost_per_request: 1.0,
                cache_create_1h_cost_per_token: None,
                long_context: None
            }
            .billable()
        );
    }

    #[test]
    fn optimized_generation_matches_reference_utf16_sha256_algorithm() {
        let mut prices = snapshot();
        let sample = Price {
            input_cost_per_token: 1.5e-6,
            output_cost_per_token: 6e-6,
            cache_create_cost_per_token: 1.875e-6,
            cache_create_1h_cost_per_token: Some(3e-6),
            cache_read_cost_per_token: 1.5e-7,
            reasoning_cost_per_token: 6e-6,
            web_search_cost_per_request: 0.01,
            long_context: Some(Box::new(LongContext {
                threshold: 200_000.0,
                price: Price {
                    input_cost_per_token: 3e-6,
                    output_cost_per_token: 12e-6,
                    cache_create_cost_per_token: 3.75e-6,
                    cache_create_1h_cost_per_token: None,
                    cache_read_cost_per_token: 3e-7,
                    reasoning_cost_per_token: 12e-6,
                    web_search_cost_per_request: 0.01,
                    long_context: None,
                },
            })),
        };
        // Include both supplementary-plane (U+1F600) and high BMP (U+FF00) keys where UTF-8 order != UTF-16 order.
        prices.insert("z-\u{1f600}".into(), sample.clone());
        prices.insert("z-\u{ff00}".into(), sample.clone());

        let mut overrides = HashMap::new();
        overrides.insert(
            "ov-\u{ff00}".into(),
            super::super::ResolvedPrice {
                price: sample.clone(),
                target_model: Some("gpt-5".into()),
            },
        );
        overrides.insert(
            "ov-\u{1f600}".into(),
            super::super::ResolvedPrice {
                price: sample,
                target_model: None,
            },
        );

        let reference = |overrides: &HashMap<String, super::super::ResolvedPrice>| -> u64 {
            let mut entries: Vec<_> = prices.iter().collect();
            entries.sort_by(|(l, _), (r, _)| l.encode_utf16().cmp(r.encode_utf16()));
            let mut hash = Sha256::new();
            hash.update(b"pricing-v2\n");
            for (name, price) in entries {
                hash.update(name);
                hash.update(b"\0");
                hash.update(price.json());
                hash.update(b"\n");
            }
            if !overrides.is_empty() {
                hash.update(b"--overrides--\n");
                let mut ov: Vec<_> = overrides.iter().collect();
                ov.sort_by(|(l, _), (r, _)| l.encode_utf16().cmp(r.encode_utf16()));
                for (name, entry) in ov {
                    hash.update(name);
                    hash.update(b"\0");
                    hash.update(entry.price.json());
                    hash.update(b"\0");
                    if let Some(target) = &entry.target_model {
                        hash.update(target);
                    }
                    hash.update(b"\n");
                }
            }
            let digest = hash.finalize();
            let mut head = [0; 8];
            head[..7].copy_from_slice(&digest[..7]);
            (u64::from_be_bytes(head) >> 12).max(1)
        };

        let empty = HashMap::new();
        let (official_gen, hasher) = official_generation_and_hasher(&prices);
        assert_eq!(official_gen, reference(&empty));
        assert_eq!(
            finalize_generation_with_overrides(hasher, &overrides),
            reference(&overrides)
        );
    }
}
