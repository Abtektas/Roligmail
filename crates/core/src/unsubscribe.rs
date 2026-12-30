//! How to leave a mailing list, from the headers of its mails (RFC 2369 and
//! RFC 8058). The sender of a mail writes them, so what they say is only
//! offered; the user decides.

use crate::compose::mime::parse_address;
use crate::compose::prefill::percent_decode;
use crate::mime::{is_deceptive, sender_authenticated};
use mail_parser::{Message, MessageParser};
use reqwest::Url;
use serde::Serialize;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Longest address that is offered.
const URL_MAX: usize = 4000;
/// Longest subject or text of a mail that is offered, in characters.
const TEXT_MAX: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "way", rename_all = "camelCase")]
pub enum Unsubscribe {
    /// One request to this https address, without a page to look at.
    OneClick { url: String },
    /// A page to open in the browser.
    Web { url: String },
    /// A mail to send.
    Mail {
        to: String,
        subject: String,
        body: String,
    },
}

/// The best way that the mail `raw` from `sender` offers. One click only if
/// the mail server vouches for the sender: it is a request to an address that
/// the mail chose.
pub fn find(raw: &[u8], sender: &str) -> Option<Unsubscribe> {
    catch_unwind(AssertUnwindSafe(|| {
        let msg = MessageParser::default().parse_headers(raw)?;
        let offers = header(&msg, "List-Unsubscribe")?;
        let mut web = None;
        let mut mail = None;
        for offer in offers.split('<').skip(1) {
            let Some((offer, _)) = offer.split_once('>') else {
                continue;
            };
            // Long ones are folded.
            let offer: String = offer.split_whitespace().collect();
            if offer.len() > URL_MAX {
                continue;
            }
            let Ok(url) = Url::parse(&offer) else {
                continue;
            };
            match url.scheme() {
                "http" | "https" if plain_host(&url) => web = web.or(Some(url)),
                "mailto" => mail = mail.or_else(|| mail_to(&url)),
                _ => {}
            }
        }
        let one_click = header(&msg, "List-Unsubscribe-Post")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case(ONE_CLICK));
        match web {
            Some(url)
                if one_click && url.scheme() == "https" && sender_authenticated(raw, sender) =>
            {
                Some(Unsubscribe::OneClick { url: url.into() })
            }
            Some(url) => Some(Unsubscribe::Web { url: url.into() }),
            None => mail,
        }
    }))
    .ok()
    .flatten()
}

/// What the request of one click says.
pub(crate) const ONE_CLICK: &str = "List-Unsubscribe=One-Click";

fn header(msg: &Message<'_>, name: &str) -> Option<String> {
    let value = msg.headers().all(name).next()?;
    Some(String::from_utf8_lossy(value.raw_value()).into_owned())
}

/// A name before an `@` could pose as the host.
fn plain_host(url: &Url) -> bool {
    url.host_str().is_some() && url.username().is_empty() && url.password().is_none()
}

/// One address, with the subject and the text that the link asks for. Other
/// fields, such as more recipients, are left out.
fn mail_to(url: &Url) -> Option<Unsubscribe> {
    let (_, to) = parse_address(&percent_decode(url.path()))?;
    if to.contains(|c: char| is_deceptive(c) || c.is_whitespace() || ",;<>\"".contains(c)) {
        return None;
    }
    let field = |name: &str| {
        let mut fields = url.query()?.split('&').filter_map(|f| f.split_once('='));
        // A `+` is itself here, unlike in a form.
        let (_, value) = fields.find(|(k, _)| k.eq_ignore_ascii_case(name))?;
        let value = percent_decode(value).replace("\r\n", "\n");
        let kept = value.chars().filter(|c| *c == '\n' || !is_deceptive(*c));
        Some(kept.take(TEXT_MAX).collect::<String>())
    };
    Some(Unsubscribe::Mail {
        to,
        subject: field("subject").unwrap_or_default().replace('\n', " "),
        body: field("body").unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTH: &str = "Authentication-Results: mx.google.com;\r\n dmarc=pass header.from=x.no\r\n";
    const POST: &str = "List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n";

    fn of(headers: &str) -> Option<Unsubscribe> {
        let raw = format!("{headers}From: News <news@x.no>\r\nSubject: Hi\r\n\r\nText");
        find(raw.as_bytes(), "news@x.no")
    }
    fn web(url: &str) -> Option<Unsubscribe> {
        Some(Unsubscribe::Web { url: url.into() })
    }

    #[test]
    fn one_click_needs_https_the_second_header_and_a_known_sender() {
        let list = "List-Unsubscribe: <mailto:u@x.no>,\r\n <https://x.no/u?\r\n id=1>\r\n";
        let url = "https://x.no/u?id=1";
        let one = Some(Unsubscribe::OneClick { url: url.into() });
        assert_eq!(of(&format!("{AUTH}{list}{POST}")), one);
        assert_eq!(of(&format!("{list}{POST}")), web(url));
        assert_eq!(of(&format!("{AUTH}{list}")), web(url));
        let http = "List-Unsubscribe: <http://x.no/u>\r\n";
        assert_eq!(of(&format!("{AUTH}{http}{POST}")), web("http://x.no/u"));
    }

    #[test]
    fn a_mail_has_one_recipient_and_plain_text() {
        let mail = |to: &str, subject: &str, body: &str| {
            Some(Unsubscribe::Mail {
                to: to.into(),
                subject: subject.into(),
                body: body.into(),
            })
        };
        let link = |l: &str| of(&format!("List-Unsubscribe: <{l}>\r\n"));
        assert_eq!(
            link("mailto:u+1@x.no?subject=stop%20a+b&bcc=evil@x.no&body=a%0D%0Ab"),
            mail("u+1@x.no", "stop a+b", "a\nb")
        );
        assert_eq!(link("MAILTO:u@x.no"), mail("u@x.no", "", ""));
        assert_eq!(link("mailto:u@x.no,evil@x.no"), None);
        assert_eq!(
            link("mailto:u@x.no?subject=a%0Ab%E2%80%AE"),
            mail("u@x.no", "a b", "")
        );
    }

    #[test]
    fn what_is_no_clear_address_is_not_offered() {
        for list in [
            "",
            "List-Unsubscribe: https://x.no/u\r\n",
            "List-Unsubscribe: <javascript:alert(1)>\r\n",
            "List-Unsubscribe: <file:///etc/passwd>\r\n",
            "List-Unsubscribe: <https://x.no@evil.example/u>\r\n",
            "List-Unsubscribe: <https://x.no/u\r\n",
            "List-Unsubscribe: <>\r\n",
        ] {
            assert_eq!(of(list), None, "{list}");
        }
        let long = format!("List-Unsubscribe: <https://x.no/{}>\r\n", "a".repeat(5000));
        assert_eq!(of(&long), None);
    }
}
