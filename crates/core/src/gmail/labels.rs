//! Gmail label names as they arrive in `X-GM-LABELS`.

use crate::{CoreError, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD;

/// Turns a raw `X-GM-LABELS` item into the label name we store: unescapes
/// quoted-string escapes (imap-proto leaves them in) and decodes modified
/// UTF-7. System labels keep their backslash: `\Inbox`, `\Sent`, ...
pub fn normalize_label(raw: &str) -> String {
    decode_mutf7(&unescape_quoted(raw))
}

/// Removes IMAP quoted-string escapes: `\\` to `\`, `\"` to `"`.
fn unescape_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.clone().next() {
                Some(n @ ('\\' | '"')) => {
                    out.push(n);
                    chars.next();
                }
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Decodes IMAP modified UTF-7 (RFC 3501 5.1.3). Non-ASCII text that is
/// already UTF-8 passes through. A malformed shift sequence is kept as is.
pub fn decode_mutf7(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('-') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let encoded = &after[..end];
        if encoded.is_empty() {
            out.push('&');
        } else if let Some(text) = decode_shifted(encoded) {
            out.push_str(&text);
        } else {
            out.push_str(&rest[start..start + 1 + end + 1]);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Modified base64 (`,` for `/`) of UTF-16BE.
fn decode_shifted(encoded: &str) -> Option<String> {
    let bytes = STANDARD_NO_PAD.decode(encoded.replace(',', "/")).ok()?;
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let units: Vec<u16> = pairs.iter().map(|&p| u16::from_be_bytes(p)).collect();
    String::from_utf16(&units).ok()
}

/// IMAP modified UTF-7, the reverse of [`decode_mutf7`].
pub fn encode_mutf7(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut shifted: Vec<u8> = Vec::new();
    let flush = |out: &mut String, shifted: &mut Vec<u8>| {
        if !shifted.is_empty() {
            let encoded = STANDARD_NO_PAD.encode(&*shifted).replace('/', ",");
            out.push('&');
            out.push_str(&encoded);
            out.push('-');
            shifted.clear();
        }
    };
    for c in s.chars() {
        if matches!(c, ' '..='~') {
            flush(&mut out, &mut shifted);
            out.push(c);
            if c == '&' {
                out.push('-');
            }
        } else {
            let mut units = [0u16; 2];
            for u in c.encode_utf16(&mut units) {
                shifted.extend(u.to_be_bytes());
            }
        }
    }
    flush(&mut out, &mut shifted);
    out
}

/// Longest name that Gmail takes, in characters.
const NAME_MAX: usize = 225;

/// Names of Gmail's own labels and folders, in lower case: as a label of the
/// user they would be refused, or mean something else.
const RESERVED: &[&str] = &[
    "inbox",
    "spam",
    "trash",
    "bin",
    "sent",
    "drafts",
    "starred",
    "important",
    "unread",
    "chats",
    "scheduled",
    "snoozed",
    "all mail",
    "[gmail]",
    "[google mail]",
];

/// The name of a label of the user, tidied: no spaces around the parts of
/// `a/b`. An error if it cannot be one.
pub fn checked_name(name: &str) -> Result<String> {
    let bad = || CoreError::Refused("not a name for a label".into());
    let name = tidy_name(name).ok_or_else(bad)?;
    let first = name.split('/').next().unwrap_or_default();
    match RESERVED.contains(&first.to_lowercase().as_str()) {
        true => Err(bad()),
        false => Ok(name),
    }
}

/// The same for a folder of Microsoft 365: one in the Inbox starts with the
/// name of the Inbox.
pub fn checked_folder(name: &str) -> Result<String> {
    tidy_name(name).ok_or_else(|| CoreError::Refused("not a name for a folder".into()))
}

fn tidy_name(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.split('/').map(str::trim).collect();
    let bad = parts.iter().any(|p| p.is_empty())
        || name.contains(char::is_control)
        || name.trim_start().starts_with('\\')
        || name.chars().count() > NAME_MAX;
    (!bad).then(|| parts.join("/"))
}

/// The name of `label` after `from` became `to`: also of a label below it.
/// `None` if that changes nothing for it.
pub fn renamed(label: &str, from: &str, to: &str) -> Option<String> {
    let rest = label.strip_prefix(from)?;
    (rest.is_empty() || rest.starts_with('/')).then(|| format!("{to}{rest}"))
}

/// The kind of a Gmail system label, as stored in `labels.system_kind`.
pub fn system_kind(label: &str) -> Option<&'static str> {
    Some(match label {
        "\\Inbox" => "INBOX",
        "\\Important" => "IMPORTANT",
        "\\Sent" => "SENT",
        "\\Starred" => "STARRED",
        "\\Draft" => "DRAFT",
        "\\Spam" => "SPAM",
        "\\Trash" => "TRASH",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutf7_there_and_back() {
        for (plain, encoded) in [
            ("Work/A b", "Work/A b"),
            ("R&D", "R&-D"),
            ("Şş & 日本", "&AV4BXw- &- &ZeVnLA-"),
            ("a😀", "a&2D3eAA-"),
        ] {
            assert_eq!(encode_mutf7(plain), encoded);
            assert_eq!(decode_mutf7(encoded), plain);
        }
    }

    #[test]
    fn names_of_labels() {
        assert_eq!(
            checked_name(" Work / Two words ").unwrap(),
            "Work/Two words"
        );
        assert_eq!(checked_name("Inbox zero").unwrap(), "Inbox zero");
        for bad in [
            "",
            " ",
            "a//b",
            "/a",
            "a/",
            "\\Inbox",
            "INBOX",
            "[Gmail]/x",
            "a\nb",
        ] {
            assert!(checked_name(bad).is_err(), "{bad:?}");
        }
        assert!(checked_name(&"ş".repeat(226)).is_err());
    }
}
