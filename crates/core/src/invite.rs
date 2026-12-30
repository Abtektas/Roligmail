//! Invitations to a meeting that come by mail (iCalendar, RFC 5545, and
//! iTIP, RFC 5546): what they say, and the answer. The sender of a mail
//! writes them, so nothing here is more than shown until the user answers.

use crate::compose::mime::parse_address;
use crate::compose::prefill::mailbox_key;
use crate::gmail::parse::days_from_civil;
use crate::mime::is_deceptive;
use mail_parser::{DateTime, MessageParser};
use serde::{Deserialize, Serialize};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The type of a calendar file.
pub const MIME: &str = "text/calendar";
/// Largest calendar file that is read, in bytes.
const FILE_MAX: usize = 512 * 1024;
/// Longest name or place that is shown, in characters.
const TEXT_MAX: usize = 300;
const DAY: i64 = 86_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invite {
    pub kind: Kind,
    pub title: String,
    pub start: When,
    /// For whole days the last one.
    pub end: Option<When>,
    pub place: Option<String>,
    /// `Name <a@x.no>` or `a@x.no`: who gets the answer.
    pub organizer: Option<String>,
    pub repeats: bool,
    /// The user is invited, and the organizer waits for an answer.
    pub answerable: bool,
    /// What the user answered.
    pub answer: Option<Answer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Invitation,
    Cancelled,
    /// A date without a question.
    Event,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "is", content = "value", rename_all = "camelCase")]
pub enum When {
    /// Unix seconds.
    At(i64),
    /// `2026-12-11`, a whole day.
    Day(String),
    /// `2026-12-11 10:00`, with the name of a time zone that the file does
    /// not explain, or without one.
    Local(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Accepted,
    Tentative,
    Declined,
}

impl Answer {
    const ALL: [Self; 3] = [Self::Accepted, Self::Tentative, Self::Declined];

    /// Starts the subject of the mail with the answer.
    fn word(self) -> &'static str {
        match self {
            Self::Accepted => "Accepted: ",
            Self::Tentative => "Maybe: ",
            Self::Declined => "Declined: ",
        }
    }

    pub fn subject(self, title: &str) -> String {
        format!("{}{title}", self.word())
    }

    /// The answer that a mail with this subject gave.
    pub fn of_subject(subject: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|a| subject.starts_with(a.word()))
    }
}

/// An invitation, and what the answer to it needs.
#[derive(Debug, Clone)]
pub struct Found {
    pub invite: Invite,
    /// The address that was invited, one of those of the user.
    pub invited: Option<String>,
    calendar: Calendar,
}

/// The invitation in the mail `raw` to one of the addresses `mine`.
pub fn find(raw: &[u8], mine: &[String]) -> Option<Found> {
    catch_unwind(AssertUnwindSafe(|| {
        let inner = crate::smime::unwrapped(raw);
        let msg = MessageParser::default().parse(inner.as_deref().unwrap_or(raw))?;
        msg.root().parts().find_map(|p| {
            let ty = p.content_type()?;
            let kind = format!("{}/{}", ty.ctype(), ty.subtype().unwrap_or_default());
            if ![MIME, "application/ics"]
                .iter()
                .any(|k| kind.eq_ignore_ascii_case(k))
            {
                return None;
            }
            match p.text() {
                Some(text) => read(&text, mine),
                None => read(&String::from_utf8_lossy(&p.decoded()), mine),
            }
        })
    }))
    .ok()
    .flatten()
}

fn read(file: &str, mine: &[String]) -> Option<Found> {
    if file.len() > FILE_MAX {
        return None;
    }
    let calendar = Calendar::parse(file);
    let method = calendar.method.as_str();
    if !matches!(method, "" | "REQUEST" | "PUBLISH" | "CANCEL" | "ADD") {
        return None;
    }
    let event = calendar.event()?;
    let text = |name: &str| {
        let value = plain(&get(event, name)?.value);
        (!value.is_empty()).then_some(value)
    };
    let start = calendar.when(get(event, "DTSTART")?)?;
    let end = calendar.end(event, &start);
    let organizer = get(event, "ORGANIZER").and_then(|o| {
        let address = mail_address(&o.value)?;
        let name = plain(o.param("CN").unwrap_or_default()).replace(['"', '<', '>'], "");
        Some(if name.is_empty() || name == address {
            address
        } else {
            format!("{name} <{address}>")
        })
    });
    let is_mine = |a: &str| mine.iter().any(|m| mailbox_key(m) == mailbox_key(a));
    let invited = event
        .iter()
        .filter(|l| l.name == "ATTENDEE")
        .filter_map(|l| mail_address(&l.value))
        .find(|a| is_mine(a));
    let cancelled = method == "CANCEL"
        || get(event, "STATUS").is_some_and(|s| s.value.eq_ignore_ascii_case("CANCELLED"));
    let kind = match method {
        _ if cancelled => Kind::Cancelled,
        "REQUEST" => Kind::Invitation,
        _ => Kind::Event,
    };
    let invite = Invite {
        kind,
        title: text("SUMMARY").unwrap_or_default(),
        start,
        end,
        place: text("LOCATION"),
        repeats: get(event, "RRULE").is_some() || get(event, "RDATE").is_some(),
        answerable: kind == Kind::Invitation
            && invited.is_some()
            && get(event, "UID").is_some()
            && organizer.as_ref().is_some_and(|o| !is_mine(o)),
        organizer,
        answer: None,
    };
    Some(Found {
        invite,
        invited,
        calendar,
    })
}

impl Found {
    /// The calendar file that tells the organizer the answer, made at `now`.
    pub fn reply(&self, answer: Answer, now: i64) -> Option<String> {
        let event = self.calendar.event()?;
        let invited = self.invited.as_ref()?;
        let state = match answer {
            Answer::Accepted => "ACCEPTED",
            Answer::Tentative => "TENTATIVE",
            Answer::Declined => "DECLINED",
        };
        let t = DateTime::from_timestamp(now);
        let mut lines: Vec<String> = [
            "BEGIN:VCALENDAR",
            "PRODID:-//Roligmail//EN",
            "VERSION:2.0",
            "METHOD:REPLY",
        ]
        .map(String::from)
        .into();
        lines.extend(self.calendar.zones.iter().flat_map(|z| z.raw.clone()));
        lines.push("BEGIN:VEVENT".into());
        for name in [
            "UID",
            "RECURRENCE-ID",
            "SEQUENCE",
            "ORGANIZER",
            "DTSTART",
            "DTEND",
            "DURATION",
            "SUMMARY",
        ] {
            lines.extend(get(event, name).map(|l| l.raw.clone()));
        }
        lines.push(format!(
            "DTSTAMP:{:04}{:02}{:02}T{:02}{:02}{:02}Z",
            t.year, t.month, t.day, t.hour, t.minute, t.second
        ));
        lines.push(format!("ATTENDEE;PARTSTAT={state}:mailto:{invited}"));
        lines.push("END:VEVENT".into());
        lines.push("END:VCALENDAR".into());
        Some(lines.iter().map(|l| fold(l)).collect())
    }
}

/// Whether a file attached to a draft is an answer of [`Found::reply`].
pub fn is_reply(bytes: &[u8]) -> bool {
    String::from_utf8_lossy(bytes).contains("\r\nMETHOD:REPLY\r\n")
}

/// Lines have at most 75 bytes; the next one goes on after a space.
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for c in line.chars() {
        if at + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            at = 1;
        }
        out.push(c);
        at += c.len_utf8();
    }
    out + "\r\n"
}

/// One line for the reader: escapes read, nothing that could disguise it.
fn plain(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    let kept: String = out
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !is_deceptive(*c))
        .collect();
    let words = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    words.chars().take(TEXT_MAX).collect()
}

fn mail_address(value: &str) -> Option<String> {
    let (scheme, address) = value.split_once(':')?;
    let (_, address) = parse_address(address)?;
    let clear = !address.contains(|c: char| is_deceptive(c) || ";<>\"\\".contains(c));
    (scheme.eq_ignore_ascii_case("mailto") && clear).then_some(address)
}

#[derive(Debug, Clone)]
struct Line {
    /// In capitals.
    name: String,
    params: Vec<(String, String)>,
    value: String,
    raw: String,
}

impl Line {
    /// `NAME;PARAM="a:b";PARAM=c:value`
    fn parse(raw: &str) -> Option<Self> {
        let mut quoted = false;
        let mut cuts = Vec::new();
        let mut colon = None;
        for (i, c) in raw.char_indices() {
            match c {
                '"' => quoted = !quoted,
                ';' if !quoted => cuts.push(i),
                ':' if !quoted => {
                    colon = Some(i);
                    break;
                }
                _ => {}
            }
        }
        let colon = colon?;
        cuts.push(colon);
        let params = cuts.windows(2).filter_map(|w| {
            let (name, value) = raw[w[0] + 1..w[1]].split_once('=')?;
            Some((name.to_uppercase(), value.trim_matches('"').to_owned()))
        });
        Some(Self {
            name: raw[..cuts[0]].trim().to_uppercase(),
            params: params.collect(),
            value: raw[colon + 1..].trim().to_owned(),
            raw: raw.to_owned(),
        })
    }

    fn param(&self, name: &str) -> Option<&str> {
        let (_, value) = self.params.iter().find(|(n, _)| n == name)?;
        Some(value)
    }
}

fn get<'a>(lines: &'a [Line], name: &str) -> Option<&'a Line> {
    lines.iter().find(|l| l.name == name)
}

#[derive(Debug, Clone, Default)]
struct Calendar {
    method: String,
    events: Vec<Vec<Line>>,
    zones: Vec<Zone>,
}

#[derive(Debug, Clone, Default)]
struct Zone {
    id: String,
    raw: Vec<String>,
    /// Its `STANDARD` and `DAYLIGHT` parts.
    parts: Vec<Vec<Line>>,
}

impl Calendar {
    fn parse(file: &str) -> Self {
        let mut unfolded: Vec<String> = Vec::new();
        for line in file.lines() {
            match (line.strip_prefix([' ', '\t']), unfolded.last_mut()) {
                (Some(more), Some(last)) => last.push_str(more),
                _ => unfolded.push(line.chars().filter(|c| *c != '\r').collect()),
            }
        }
        let mut out = Self::default();
        let mut open: Vec<String> = Vec::new();
        for raw in unfolded {
            let Some(line) = Line::parse(&raw) else {
                continue;
            };
            let part = line.value.to_uppercase();
            if line.name == "BEGIN" {
                open.push(part.clone());
                match part.as_str() {
                    "VEVENT" => out.events.push(Vec::new()),
                    "VTIMEZONE" => out.zones.push(Zone::default()),
                    _ => {}
                }
            }
            let inside: Vec<&str> = open.iter().map(String::as_str).collect();
            if let ["VCALENDAR", "VTIMEZONE", ..] = inside[..]
                && let Some(zone) = out.zones.last_mut()
            {
                zone.raw.push(raw);
            }
            match (line.name.as_str(), &inside[..]) {
                ("BEGIN", ["VCALENDAR", "VTIMEZONE", _]) => {
                    if let Some(zone) = out.zones.last_mut() {
                        zone.parts.push(Vec::new());
                    }
                }
                ("BEGIN", _) => {}
                ("END", _) => {
                    open.pop();
                }
                ("METHOD", ["VCALENDAR"]) => out.method = part,
                ("TZID", ["VCALENDAR", "VTIMEZONE"]) => {
                    if let Some(zone) = out.zones.last_mut() {
                        zone.id = line.value;
                    }
                }
                (_, ["VCALENDAR", "VTIMEZONE", _]) => {
                    if let Some(part) = out.zones.last_mut().and_then(|z| z.parts.last_mut()) {
                        part.push(line);
                    }
                }
                (_, ["VCALENDAR", "VEVENT"]) => {
                    if let Some(event) = out.events.last_mut() {
                        event.push(line);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The one event of the file: a series comes before its changed dates. A
    /// file with several events is an export, not an invitation.
    fn event(&self) -> Option<&[Line]> {
        let id = |e: &[Line]| get(e, "UID").map(|l| l.value.clone());
        let first = self.events.first()?;
        if self.events.iter().any(|e| id(e) != id(first)) {
            return None;
        }
        let series = self
            .events
            .iter()
            .find(|e| get(e, "RECURRENCE-ID").is_none());
        Some(series.unwrap_or(first))
    }

    fn when(&self, line: &Line) -> Option<When> {
        let utc = line.value.strip_suffix(['Z', 'z']);
        let (day, time) = wall_time(utc.unwrap_or(&line.value))?;
        let Some(time) = time else {
            return Some(When::Day(day_text(day)));
        };
        let wall = day * DAY + time;
        if utc.is_some() {
            return Some(When::At(wall));
        }
        let id = line.param("TZID");
        let zone = id.and_then(|id| self.zones.iter().find(|z| z.id == id));
        Some(match zone.and_then(|z| z.offset(wall)) {
            Some(offset) => When::At(wall - offset),
            None => When::Local(local_text(wall, id)),
        })
    }

    fn end(&self, event: &[Line], start: &When) -> Option<When> {
        if let Some(line) = get(event, "DTEND") {
            // The first day that is free again.
            if let (When::Day(_), Some((day, None))) = (start, wall_time(&line.value)) {
                let (first, _) = wall_time(&get(event, "DTSTART")?.value)?;
                return Some(When::Day(day_text((day - 1).max(first))));
            }
            return self.when(line);
        }
        let length = duration(&get(event, "DURATION")?.value)?;
        let line = get(event, "DTSTART")?;
        match start {
            When::At(at) => Some(When::At(at + length)),
            When::Day(_) => {
                let (first, _) = wall_time(&line.value)?;
                Some(When::Day(day_text(first + (length / DAY - 1).max(0))))
            }
            When::Local(_) => {
                let (day, time) = wall_time(&line.value)?;
                let wall = day * DAY + time? + length;
                Some(When::Local(local_text(wall, line.param("TZID"))))
            }
        }
    }
}

/// `20261211` or `20261211T100000` as days since 1970 and seconds of the day.
fn wall_time(value: &str) -> Option<(i64, Option<i64>)> {
    let (date, time) = match value.split_once(['T', 't']) {
        Some((d, t)) => (d, Some(t)),
        None => (value, None),
    };
    let digits = |s: &str, len: usize| s.len() == len && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(date, 8) || time.is_some_and(|t| !digits(t, 6)) {
        return None;
    }
    let num = |s: &str| s.parse::<i64>().ok();
    let (y, m, d) = (num(&date[..4])?, num(&date[4..6])?, num(&date[6..])?);
    if y < 1 || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let time = match time {
        Some(t) => {
            let (h, m, s) = (num(&t[..2])?, num(&t[2..4])?, num(&t[4..])?);
            if h > 23 || m > 59 || s > 60 {
                return None;
            }
            Some(h * 3600 + m * 60 + s)
        }
        None => None,
    };
    Some((days_from_civil(y, m, d), time))
}

fn day_text(day: i64) -> String {
    let t = DateTime::from_timestamp(day * DAY);
    format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)
}

fn local_text(wall: i64, zone: Option<&str>) -> String {
    let time = wall.rem_euclid(DAY) / 60;
    let day = day_text(wall.div_euclid(DAY));
    let text = format!("{day} {:02}:{:02}", time / 60, time % 60);
    match zone.map(plain).filter(|z| !z.is_empty()) {
        Some(zone) => format!("{text} ({zone})"),
        None => text,
    }
}

/// `P1D`, `PT1H30M`, `P1W` in seconds.
fn duration(value: &str) -> Option<i64> {
    let rest = value.trim_start_matches('+').strip_prefix('P')?;
    let mut total: i64 = 0;
    let mut number = String::new();
    for c in rest.chars() {
        let unit = match c {
            '0'..='9' => {
                number.push(c);
                continue;
            }
            'T' => continue,
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        let count: i64 = std::mem::take(&mut number).parse().ok()?;
        // Ten years are more than any meeting.
        total = total.checked_add(count.checked_mul(unit)?)?;
        if total > 3660 * DAY {
            return None;
        }
    }
    Some(total)
}

impl Zone {
    /// Seconds east of UTC when the clocks there show `wall`: the part that
    /// began last.
    fn offset(&self, wall: i64) -> Option<i64> {
        let mut began: Option<(i64, i64)> = None;
        let mut first: Option<(i64, i64)> = None;
        for part in &self.parts {
            let to = utc_offset(&get(part, "TZOFFSETTO")?.value)?;
            let (day, time) = wall_time(&get(part, "DTSTART")?.value)?;
            let start = day * DAY + time?;
            let from = get(part, "TZOFFSETFROM").and_then(|l| utc_offset(&l.value));
            if first.is_none_or(|(at, _)| start < at) {
                first = Some((start, from.unwrap_or(to)));
            }
            let mut starts = vec![start];
            if let Some(rule) = get(part, "RRULE") {
                starts.extend(yearly(&rule.value, start, wall)?);
            }
            for l in part.iter().filter(|l| l.name == "RDATE") {
                for date in l.value.split(',') {
                    let (day, time) = wall_time(date)?;
                    starts.push(day * DAY + time?);
                }
            }
            let last = starts.into_iter().filter(|s| *s <= wall).max();
            if let Some(at) = last
                && began.is_none_or(|(b, _)| at > b)
            {
                began = Some((at, to));
            }
        }
        began.or(first).map(|(_, offset)| offset)
    }
}

/// `+0100` or `-023000` in seconds.
fn utc_offset(value: &str) -> Option<i64> {
    let (sign, digits) = match value.split_at_checked(1)? {
        ("+", d) => (1, d),
        ("-", d) => (-1, d),
        _ => return None,
    };
    if !matches!(digits.len(), 4 | 6) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = |r: std::ops::Range<usize>| digits.get(r).map_or(Some(0), |d| d.parse::<i64>().ok());
    Some(sign * (n(0..2)? * 3600 + n(2..4)? * 60 + n(4..6)?))
}

/// When a rule such as `FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU` that began at
/// `start` came true in the year of `wall` and the one before. `None` for a
/// rule of another kind.
fn yearly(rule: &str, start: i64, wall: i64) -> Option<Vec<i64>> {
    let rule = rule.to_uppercase();
    let field = |name: &str| {
        let mut fields = rule.split(';').filter_map(|f| f.split_once('='));
        fields.find(|(n, _)| *n == name).map(|(_, v)| v)
    };
    let known = field("FREQ") == Some("YEARLY")
        && field("INTERVAL").is_none_or(|i| i == "1")
        && field("COUNT").is_none();
    if !known {
        return None;
    }
    let first = DateTime::from_timestamp(start);
    let month: i64 = match field("BYMONTH") {
        Some(m) => m.parse().ok().filter(|m| (1..=12).contains(m))?,
        None => i64::from(first.month),
    };
    let from_day = match field("BYMONTHDAY") {
        Some(days) => {
            let days = days.split(',').map(|d| d.parse::<i64>().ok());
            let first = days.collect::<Option<Vec<_>>>()?.into_iter().min()?;
            Some((1..=31).contains(&first).then_some(first)?)
        }
        None => None,
    };
    let weekday = match field("BYDAY") {
        Some(d) => {
            let (nth, name) = d.split_at_checked(d.len().checked_sub(2)?)?;
            // 1970-01-01 was a Thursday.
            let names = ["TH", "FR", "SA", "SU", "MO", "TU", "WE"];
            let day = names.iter().position(|n| *n == name)? as i64;
            let nth: i64 = if nth.is_empty() { 1 } else { nth.parse().ok()? };
            (nth != 0 && nth.abs() <= 5).then_some(Some((nth, day)))?
        }
        None => None,
    };
    let until = match field("UNTIL") {
        Some(u) => {
            let (day, time) = wall_time(u.trim_end_matches('Z'))?;
            // In UTC there and not here; a day covers the difference.
            day * DAY + time.unwrap_or(0) + DAY
        }
        None => i64::MAX,
    };
    let year = i64::from(DateTime::from_timestamp(wall).year);
    let time = start.rem_euclid(DAY);
    let on = |year: i64| {
        let first_of = days_from_civil(year, month, 1);
        let day = match weekday {
            Some((nth, weekday)) if nth > 0 => {
                let from = first_of + from_day.unwrap_or(1) - 1;
                from + (weekday - from).rem_euclid(7) + (nth - 1) * 7
            }
            Some((nth, weekday)) => {
                let last = days_from_civil(year + month / 12, month % 12 + 1, 1) - 1;
                last - (last - weekday).rem_euclid(7) + (nth + 1) * 7
            }
            None => first_of + from_day.unwrap_or(i64::from(first.day)) - 1,
        };
        day * DAY + time
    };
    let mut starts = vec![on(year - 1), on(year)];
    starts.retain(|s| *s >= start && *s <= until);
    Some(starts)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OSLO: &str = "BEGIN:VTIMEZONE\nTZID:Europe/Oslo\nBEGIN:DAYLIGHT\nTZOFFSETFROM:+0100\n\
        TZOFFSETTO:+0200\nDTSTART:19700329T020000\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\n\
        END:DAYLIGHT\nBEGIN:STANDARD\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0100\n\
        DTSTART:19701025T030000\nRRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\nEND:STANDARD\n\
        END:VTIMEZONE\n";
    const PEOPLE: &str = "UID:1@x.no\nORGANIZER;CN=\"Ada; L\":mailto:ada@x.no\n\
        ATTENDEE;PARTSTAT=NEEDS-ACTION:mailto:bo@x.no\nATTENDEE:MAILTO:me@x.no\n";

    fn calendar(method: &str, zone: &str, event: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\nVERSION:2.0\nMETHOD:{method}\n{zone}BEGIN:VEVENT\n{event}\
             BEGIN:VALARM\nSUMMARY:no\nEND:VALARM\nEND:VEVENT\nEND:VCALENDAR\n"
        )
    }
    fn of(method: &str, zone: &str, event: &str) -> Option<Found> {
        read(&calendar(method, zone, event), &["me@x.no".into()])
    }
    fn times(zone: &str, event: &str) -> (When, Option<When>) {
        let invite = of("REQUEST", zone, event).unwrap().invite;
        (invite.start, invite.end)
    }

    #[test]
    fn an_invitation_says_what_when_where_and_who() {
        let event = format!(
            "{PEOPLE}DTSTART:20261211T100000Z\nDTEND:20261211T103000Z\nSUMMARY:Lunch\\, then\n  \
             work\\nmore\u{202e}\nLOCATION:Room 1\nRRULE:FREQ=WEEKLY\n"
        );
        let found = of("REQUEST", "", &event).unwrap();
        assert_eq!(
            found.invite,
            Invite {
                kind: Kind::Invitation,
                title: "Lunch, then work more".into(),
                start: When::At(1_796_983_200),
                end: Some(When::At(1_796_985_000)),
                place: Some("Room 1".into()),
                organizer: Some("Ada; L <ada@x.no>".into()),
                repeats: true,
                answerable: true,
                answer: None,
            }
        );
        assert_eq!(found.invited.as_deref(), Some("me@x.no"));
    }

    #[test]
    fn clocks_follow_the_rules_in_the_file() {
        let at = |zone: &str, id: &str, t: &str| times(zone, &format!("DTSTART;TZID={id}:{t}\n")).0;
        let utc = |t: &str| times("", &format!("DTSTART:{t}Z\n")).0;
        for (local, there) in [
            ("20260328T100000", "20260328T090000"),
            ("20260329T100000", "20260329T080000"),
            ("20260701T100000", "20260701T080000"),
            ("20261025T100000", "20261025T090000"),
            ("20270101T100000", "20270101T090000"),
        ] {
            assert_eq!(at(OSLO, "Europe/Oslo", local), utc(there), "{local}");
        }
        // Outlook: a name of its own, and rules since 1601.
        let new_york = "BEGIN:VTIMEZONE\nTZID:Eastern Standard Time\nBEGIN:STANDARD\n\
            DTSTART:16010101T020000\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\n\
            RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=1SU;BYMONTH=11\nEND:STANDARD\nBEGIN:DAYLIGHT\n\
            DTSTART:16010101T020000\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\n\
            RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=2SU;BYMONTH=3\nEND:DAYLIGHT\nEND:VTIMEZONE\n";
        let id = "\"Eastern Standard Time\"";
        assert_eq!(at(new_york, id, "20260307T100000"), utc("20260307T150000"));
        assert_eq!(at(new_york, id, "20260308T100000"), utc("20260308T140000"));
        assert_eq!(at(new_york, id, "20261101T100000"), utc("20261101T150000"));
        let fixed = "BEGIN:VTIMEZONE\nTZID:T\nBEGIN:STANDARD\nDTSTART:19700101T000000\n\
            TZOFFSETFROM:+0300\nTZOFFSETTO:+0300\nEND:STANDARD\nEND:VTIMEZONE\n";
        assert_eq!(at(fixed, "T", "20261211T130000"), utc("20261211T100000"));
    }

    #[test]
    fn a_zone_without_rules_keeps_its_name() {
        let local = |t: &str| When::Local(t.into());
        assert_eq!(
            times("", "DTSTART;TZID=Mars:20261211T233000\nDURATION:PT1H\n"),
            (
                local("2026-12-11 23:30 (Mars)"),
                Some(local("2026-12-12 00:30 (Mars)"))
            )
        );
        assert_eq!(
            times("", "DTSTART:20261211T090000\n"),
            (local("2026-12-11 09:00"), None)
        );
        let odd = OSLO.replace("YEARLY", "DAILY");
        assert_eq!(
            times(&odd, "DTSTART;TZID=Europe/Oslo:20261211T090000\n").0,
            local("2026-12-11 09:00 (Europe/Oslo)")
        );
    }

    #[test]
    fn whole_days_end_on_the_last_one() {
        let day = |d: &str| When::Day(d.into());
        for (event, first, last) in [
            ("DTEND;VALUE=DATE:20270102\n", "2026-12-31", "2027-01-01"),
            ("DTEND;VALUE=DATE:20261231\n", "2026-12-31", "2026-12-31"),
            ("DURATION:P2D\n", "2026-12-31", "2027-01-01"),
        ] {
            let event = format!("DTSTART;VALUE=DATE:20261231\n{event}");
            assert_eq!(times("", &event), (day(first), Some(day(last))), "{event}");
        }
    }

    #[test]
    fn only_who_was_invited_by_someone_else_answers() {
        let event = format!("{PEOPLE}DTSTART:20261211T100000Z\n");
        let state = |method: &str, event: &str| {
            of(method, "", event).map(|f| (f.invite.kind, f.invite.answerable))
        };
        assert_eq!(state("REQUEST", &event), Some((Kind::Invitation, true)));
        assert_eq!(state("CANCEL", &event), Some((Kind::Cancelled, false)));
        assert_eq!(state("PUBLISH", &event), Some((Kind::Event, false)));
        assert_eq!(state("REPLY", &event), None);
        for (from, to) in [
            ("me@x.no", "other@x.no"),
            ("ada@x.no", "me@x.no"),
            ("mailto:ada@x.no", "https://x.no"),
            ("mailto:ada@x.no", "mailto:ada@x.no;evil@x.no"),
        ] {
            let event = event.replace(from, to);
            assert_eq!(state("REQUEST", &event), Some((Kind::Invitation, false)));
        }
        assert_eq!(state("REQUEST", PEOPLE), None, "no date");
        let two = calendar("PUBLISH", "", &event).replace(
            "END:VCALENDAR",
            "BEGIN:VEVENT\nUID:2\nDTSTART:20261211T100000Z\nEND:VEVENT\nEND:VCALENDAR",
        );
        assert!(read(&two, &[]).is_none(), "an export");
    }

    #[test]
    fn the_answer_repeats_what_it_answers() {
        let title = "A long name ".repeat(12);
        let event = format!(
            "{PEOPLE}SEQUENCE:3\nDTSTART;TZID=Europe/Oslo:20261211T100000\nSUMMARY:{title}\n\
             DESCRIPTION:not repeated\n"
        );
        let found = of("REQUEST", OSLO, &event).unwrap();
        let file = found.reply(Answer::Tentative, 1_796_983_200).unwrap();
        assert!(file.split("\r\n").all(|l| l.len() <= 75));
        assert!(is_reply(file.as_bytes()));
        let back = Calendar::parse(&file);
        assert_eq!((back.method.as_str(), back.zones.len()), ("REPLY", 1));
        let event = back.event().unwrap();
        let value = |name: &str| get(event, name).map(|l| l.value.clone());
        assert_eq!(value("UID").as_deref(), Some("1@x.no"));
        assert_eq!(value("SEQUENCE").as_deref(), Some("3"));
        assert_eq!(value("SUMMARY").as_deref(), Some(title.trim()));
        assert_eq!(value("DTSTAMP").as_deref(), Some("20261211T100000Z"));
        assert_eq!(value("DESCRIPTION"), None);
        let people: Vec<_> = event.iter().filter(|l| l.name == "ATTENDEE").collect();
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].value, "mailto:me@x.no");
        assert_eq!(people[0].param("PARTSTAT"), Some("TENTATIVE"));
        assert_eq!(
            back.when(get(event, "DTSTART").unwrap()),
            Some(found.invite.start)
        );
    }

    #[test]
    fn a_broken_file_is_no_invitation() {
        for event in [
            "DTSTART:2026\n",
            "DTSTART:20261311T100000Z\n",
            "DTSTART:20261211T990000Z\n",
            "DTSTART;TZID=\"x:20261211T100000\n",
            "DTSTART:ååååååå\n",
            "END:VEVENT\nEND:VCALENDAR\nEND:X\nEND:X\n",
        ] {
            assert!(of("REQUEST", "", event).is_none(), "{event}");
        }
        for zone in [
            "RRULE:FREQ=YEARLY;BYDAY=Å",
            "RRULE:FREQ=YEARLY;BYDAY=9999999999SU",
        ] {
            let zone = OSLO.replace("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU", zone);
            let start = times(&zone, "DTSTART;TZID=Europe/Oslo:20260701T100000\n").0;
            assert!(matches!(start, When::Local(_)));
        }
    }
}
