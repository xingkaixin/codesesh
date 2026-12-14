use super::role_name;
use crate::model::{Message, SessionReference};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

#[inline]
fn utf16_len(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.encode_utf16().count()
    }
}

#[inline]
fn write_u64_decimal(mut n: u64, buf: &mut [u8; 24]) -> &[u8] {
    let mut i = buf.len();
    buf[i - 1] = b':';
    i -= 1;
    if n == 0 {
        i -= 1;
        buf[i] = b'0';
    } else {
        while n > 0 {
            i -= 1;
            buf[i] = b'0' + (n % 10) as u8;
            n /= 10;
        }
    }
    i -= 1;
    buf[i] = b'v';
    &buf[i..]
}

#[inline]
fn field(hash: &mut Sha256, value: Option<&str>) {
    if let Some(text) = value {
        let mut header = [0u8; 24];
        hash.update(write_u64_decimal(utf16_len(text) as u64, &mut header));
        hash.update(text.as_bytes());
        hash.update(b";");
    } else {
        hash.update(b"n;");
    }
}

pub fn initial(reference: &SessionReference) -> String {
    let mut hash = Sha256::new();
    hash.update(b"codesesh-session-messages\0");
    if reference.source_node_id != crate::model::LOCAL_SOURCE_NODE_ID {
        field(&mut hash, Some(&reference.source_node_id));
    }
    for value in ["2", &reference.agent_name, &reference.session_id] {
        field(&mut hash, Some(value));
    }
    crate::hash::hex(&hash.finalize())
}

pub fn advance(
    previous: &str,
    message: &Message,
    parts: &str,
    tokens: Option<&str>,
    format: i64,
) -> Result<String> {
    let cost_source = message
        .cost_source
        .as_ref()
        .map(crate::model::CostSource::as_str);
    let mut cost_buf = ryu_js::Buffer::new();
    let cost = message.cost.map(|value| cost_buf.format(value));
    let mut completed_buf = ryu_js::Buffer::new();
    let completed = message
        .time_completed
        .map(|value| completed_buf.format(value));
    let mut created_buf = ryu_js::Buffer::new();
    let created = created_buf.format(message.time_created);
    let format_owned;
    let format_str = match format {
        1 => "1",
        0 => "0",
        other => {
            format_owned = other.to_string();
            format_owned.as_str()
        }
    };
    let mut hash = Sha256::new();
    hash.update(b"codesesh-session-messages-chain\0");
    for value in [
        Some(previous),
        Some(message.id.as_str()),
        Some(role_name(&message.role)),
        Some(created),
        completed,
        message.agent.as_deref(),
        message.mode.as_deref(),
        message.model.as_deref(),
        message.provider.as_deref(),
        tokens,
        cost,
        cost_source,
        Some(parts),
        Some(format_str),
        message.subagent_id.as_deref(),
        message.nickname.as_deref(),
    ] {
        field(&mut hash, value);
    }
    if message.automated == Some(true) {
        field(&mut hash, Some("automated"));
    }
    Ok(crate::hash::hex(&hash.finalize()))
}

pub fn encode(count: usize, digest: &str) -> Result<String> {
    Ok(URL_SAFE_NO_PAD.encode(format!(
        "{{\"version\":2,\"count\":{count},\"digest\":\"{digest}\"}}"
    )))
}

pub(super) fn with_cost_revision(digest: &str, revision: u64) -> String {
    if revision == 0 {
        return digest.into();
    }
    crate::hash::hex(&Sha256::digest(format!("{digest}:pricing:{revision}")))
}
