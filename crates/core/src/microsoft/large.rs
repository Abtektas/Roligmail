//! Mail that is too large for one request.
//!
//! The mail is made without its largest files, and those follow one by one.
//! Until the last one is there the draft has another Message-ID, so that a half
//! one is never found, sent or taken for the whole. A later try removes it.

use super::http::Body;
use super::{MAX_MIME, Mailbox, TOO_LARGE, text};
use crate::{CoreError, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use mail_parser::MessageParser;
use reqwest::Method;
use serde_json::{Value, json};

/// Graph takes smaller files in one request, and larger ones only in pieces.
const IN_PIECES: usize = 2_900_000;
/// Graph wants less than 4 MB in each piece.
const PIECE: usize = 10 * 320 * 1024;

struct File {
    name: String,
    mime: String,
    content_id: Option<String>,
    bytes: Vec<u8>,
}

/// The Message-ID of a mail whose files are not all there.
fn unfinished(mid: &str) -> String {
    format!("unfinished.{mid}")
}

/// Takes the largest files out of `raw` until the rest fits in one request, and
/// gives that the Message-ID of an unfinished mail.
fn split(raw: &[u8], mid: &str) -> Option<(Vec<u8>, Vec<File>)> {
    let mail = MessageParser::default().parse(raw)?;
    // What is signed must stay as it is, and an encrypted mail is one part.
    if !mail.root_part().is_multipart()
        || mail
            .parts()
            .any(|p| p.is_content_type("multipart", "signed"))
    {
        return None;
    }
    let mut parts: Vec<_> = mail.attachments().collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.raw().len()));
    let mut left = raw.len();
    let mut out = Vec::new();
    for part in parts {
        if left <= MAX_MIME {
            break;
        }
        // From the line of the boundary before it up to the one after it.
        let line = b"\r\n--";
        let (header, end) = (part.offset_header() as usize, part.offset_end() as usize);
        let start = raw[..header.checked_sub(2)?]
            .windows(line.len())
            .rposition(|w| w == line)?;
        if !raw.get(end..)?.starts_with(line) {
            return None;
        }
        left -= end - start;
        let mime = part.content_type().map(|c| match c.subtype() {
            Some(sub) => format!("{}/{sub}", c.ctype()),
            None => c.ctype().to_owned(),
        });
        let file = File {
            name: part.attachment_name().unwrap_or("attachment").to_owned(),
            mime: mime.unwrap_or_else(|| "application/octet-stream".into()),
            content_id: part.content_id().map(str::to_owned),
            bytes: part.decoded().into_owned(),
        };
        out.push((start..end, file));
    }
    if left > MAX_MIME {
        return None;
    }
    // In the order of the mail.
    out.sort_by_key(|(cut, _)| cut.start);
    let mut small = Vec::with_capacity(left + 16);
    let mut at = 0;
    let mut files = Vec::new();
    for (cut, file) in out {
        small.extend_from_slice(raw.get(at..cut.start)?);
        at = cut.end;
        files.push(file);
    }
    small.extend_from_slice(raw.get(at..)?);
    let id = format!("<{mid}>");
    let at = small.windows(id.len()).position(|w| w == id.as_bytes())?;
    small.splice(at + 1..at + 1 + mid.len(), unfinished(mid).into_bytes());
    Some((small, files))
}

impl Mailbox {
    /// Makes a draft of a mail of any size. Returns it as Graph describes it.
    /// After an error there is none.
    pub(super) async fn create_whole(&self, raw: &[u8]) -> Result<Value> {
        if raw.len() <= MAX_MIME {
            return self.create(raw).await;
        }
        let too_large = || CoreError::Rejected(TOO_LARGE.into());
        let mid = super::send::message_id(raw).ok_or_else(too_large)?;
        let (small, files) = split(raw, &mid).ok_or_else(too_large)?;
        self.remove_unfinished(&mid).await?;
        let made = self.create(&small).await?;
        let id = text(&made, "id")?;
        match self.fill(id, &mid, &files).await {
            Ok(whole) => Ok(whole),
            Err(e) => {
                // If this fails too, the next try finds it by its Message-ID.
                if let Err(e) = self.delete(id).await {
                    tracing::warn!(class = e.class(), "unfinished draft not removed");
                }
                Err(e)
            }
        }
    }

    /// Removes what is left of a try that was cut off.
    pub(super) async fn remove_unfinished(&self, mid: &str) -> Result<()> {
        for m in self.find_mid(&unfinished(mid)).await? {
            if m["isDraft"] == true {
                self.delete(text(&m, "id")?).await?;
            }
        }
        Ok(())
    }

    async fn fill(&self, id: &str, mid: &str, files: &[File]) -> Result<Value> {
        for file in files {
            self.attach(id, file).await?;
        }
        let url = self.graph.url(&["messages", id], &[]);
        let change = Body::Json(json!({ "internetMessageId": format!("<{mid}>") }));
        self.graph.send(Method::PATCH, url, change).await?.json()
    }

    async fn attach(&self, id: &str, file: &File) -> Result<()> {
        let mut item = json!({
            "name": file.name,
            "contentType": file.mime,
            "isInline": file.content_id.is_some(),
        });
        if let Some(cid) = &file.content_id {
            item["contentId"] = cid.as_str().into();
        }
        if file.bytes.len() < IN_PIECES {
            item["@odata.type"] = "#microsoft.graph.fileAttachment".into();
            item["contentBytes"] = STANDARD.encode(&file.bytes).into();
            let url = self.graph.url(&["messages", id, "attachments"], &[]);
            let reply = self.graph.send_mail(Method::POST, url, Body::Json(item));
            return reply.await?.ok().map(drop);
        }
        item["attachmentType"] = "file".into();
        item["size"] = file.bytes.len().into();
        let steps = ["messages", id, "attachments", "createUploadSession"];
        let body = Body::Json(json!({ "AttachmentItem": item }));
        let url = self.graph.url(&steps, &[]);
        let session = self.graph.send(Method::POST, url, body).await?.json()?;
        let to = self.graph.upload_url(text(&session, "uploadUrl")?)?;
        for (i, piece) in file.bytes.chunks(PIECE).enumerate() {
            let reply = self
                .graph
                .put_piece(&to, piece, i * PIECE, file.bytes.len());
            reply.await?.ok().map_err(|e| match e {
                CoreError::Rejected(_) | CoreError::Throttled => e,
                // It speaks of the upload, not of the mail or the account.
                e => CoreError::Imap(format!("Microsoft Graph: a file did not go up: {e}")),
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(files: &[(&str, usize)], kind: &str) -> Vec<u8> {
        let mut raw = format!(
            "Message-ID: <a@x.example>\r\nSubject: s\r\nMIME-Version: 1.0\r\n\
             Content-Type: multipart/{kind}; boundary=\"b\"\r\n\r\n\
             --b\r\nContent-Type: text/plain\r\n\r\n-- \r\nhello <a@x.example>\r\n"
        );
        for (name, size) in files {
            let line = STANDARD.encode([b'x'; 57]) + "\r\n";
            raw += &format!(
                "--b\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; \
                 filename=\"{name}\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{}",
                line.repeat(size / 57)
            );
        }
        (raw + "--b--\r\n").into_bytes()
    }

    #[test]
    fn only_as_many_files_are_taken_out_as_needed() {
        let raw = mail(&[("a", 570_000), ("b", 2_850_000), ("c", 57)], "mixed");
        let (small, files) = split(&raw, "a@x.example").unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(
            (files[0].name.as_str(), files[0].mime.as_str()),
            ("b", "application/pdf")
        );
        assert_eq!(files[0].bytes, vec![b'x'; 2_850_000]);
        let mut left = mail(&[("a", 570_000), ("c", 57)], "mixed");
        let id = b"Message-ID: <".len();
        left.splice(id..id, b"unfinished.".iter().copied());
        assert!(small == left, "the rest is as it was");
    }

    #[test]
    fn what_cannot_be_split_stays_whole() {
        assert!(split(&mail(&[("a", 5_700_000)], "signed"), "a@x.example").is_none());
        assert!(split(&vec![b'x'; 3_000_000], "a@x.example").is_none());
        let mut text = mail(&[("a", 57)], "mixed");
        let at = text.len() - 7;
        text.splice(at..at, vec![b'y'; 3_000_000]);
        assert!(split(&text, "a@x.example").is_none());
    }
}
