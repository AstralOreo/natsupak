//! Turns raw game output into structured log entries.
//!
//! Since 1.7 Mojang's log4j config prints XML `<log4j:Event>` blocks for
//! launchers to parse; older versions and stderr print plain lines.

use serde::Serialize;

use crate::launch::{LogLine, LogStream};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
    Unknown,
}

impl LogLevel {
    fn parse(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "TRACE" | "FINEST" | "FINER" => Self::Trace,
            "DEBUG" | "FINE" | "CONFIG" => Self::Debug,
            "INFO" => Self::Info,
            "WARN" | "WARNING" => Self::Warn,
            "ERROR" | "SEVERE" => Self::Error,
            "FATAL" => Self::Fatal,
            _ => Self::Unknown,
        }
    }

    /// Finds a level marker in a plain line: `[main/WARN]`, `[INFO]`, `[Render thread/ERROR]:`.
    fn sniff(line: &str) -> Self {
        for open in ['/', '['] {
            for (i, _) in line.match_indices(open) {
                let rest = &line[i + 1..];
                if let Some(end) = rest.find(']') {
                    let level = Self::parse(&rest[..end]);
                    if level != Self::Unknown {
                        return level;
                    }
                }
            }
        }
        Self::Unknown
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogEntry {
    pub level: LogLevel,
    /// Unix milliseconds, when the game reported one.
    pub timestamp: Option<u64>,
    pub thread: Option<String>,
    pub logger: Option<String>,
    pub text: String,
    pub stream: LogStream,
}

/// Feed lines in order; XML events spanning several lines are buffered.
#[derive(Debug, Default)]
pub struct LogParser {
    pending: Option<String>,
}

const EVENT_START: &str = "<log4j:Event";
const EVENT_END: &str = "</log4j:Event>";

impl LogParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, line: &LogLine) -> Option<LogEntry> {
        if let Some(buf) = &mut self.pending {
            buf.push('\n');
            buf.push_str(&line.text);
            if line.text.contains(EVENT_END) {
                let xml = self.pending.take().unwrap_or_default();
                return Some(parse_event(&xml, line.stream));
            }
            return None;
        }
        if line.text.trim_start().starts_with(EVENT_START) {
            if line.text.contains(EVENT_END) {
                return Some(parse_event(&line.text, line.stream));
            }
            self.pending = Some(line.text.clone());
            return None;
        }
        Some(LogEntry {
            level: LogLevel::sniff(&line.text),
            timestamp: None,
            thread: None,
            logger: None,
            text: line.text.clone(),
            stream: line.stream,
        })
    }

    /// Returns a half-received event as plain text (e.g. when the game dies mid-event).
    pub fn flush(&mut self) -> Option<LogEntry> {
        self.pending.take().map(|text| LogEntry {
            level: LogLevel::Unknown,
            timestamp: None,
            thread: None,
            logger: None,
            text,
            stream: LogStream::Stdout,
        })
    }
}

fn attr<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let head = &xml[..xml.find('>').unwrap_or(xml.len())];
    let key = format!(" {name}=\"");
    let start = head.find(&key)? + key.len();
    let len = head[start..].find('"')?;
    Some(&head[start..start + len])
}

fn cdata<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let after = &xml[xml.find(&open)? + open.len()..];
    let after = after.trim_start();
    let body = after.strip_prefix("<![CDATA[")?;
    Some(&body[..body.find("]]>")?])
}

fn parse_event(xml: &str, stream: LogStream) -> LogEntry {
    let mut text = cdata(xml, "log4j:Message").unwrap_or_default().to_owned();
    if let Some(t) = cdata(xml, "log4j:Throwable") {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(t.trim_end());
    }
    LogEntry {
        level: attr(xml, "level").map_or(LogLevel::Unknown, LogLevel::parse),
        timestamp: attr(xml, "timestamp").and_then(|t| t.parse().ok()),
        thread: attr(xml, "thread").map(str::to_owned),
        logger: attr(xml, "logger").map(str::to_owned),
        text,
        stream,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> LogLine {
        LogLine {
            stream: LogStream::Stdout,
            text: text.into(),
        }
    }

    #[test]
    fn parses_multiline_xml_event_with_throwable() {
        let mut p = LogParser::new();
        let lines = [
            r#"<log4j:Event logger="net.minecraft.client.Minecraft" timestamp="1795764564775" level="ERROR" thread="Download-2">"#,
            "  <log4j:Message><![CDATA[Failed to fetch]]></log4j:Message>",
            "  <log4j:Throwable><![CDATA[java.io.IOException: 401",
            "\tat a.b.C(C.java:70)",
            "]]></log4j:Throwable>",
            "</log4j:Event>",
        ];
        let out: Vec<_> = lines.iter().filter_map(|l| p.feed(&line(l))).collect();
        assert_eq!(out.len(), 1);
        let e = &out[0];
        assert_eq!(e.level, LogLevel::Error);
        assert_eq!(e.timestamp, Some(1795764564775));
        assert_eq!(e.thread.as_deref(), Some("Download-2"));
        assert_eq!(e.logger.as_deref(), Some("net.minecraft.client.Minecraft"));
        assert_eq!(e.text, "Failed to fetch\njava.io.IOException: 401\n\tat a.b.C(C.java:70)");
    }

    #[test]
    fn plain_lines_get_a_sniffed_level() {
        let mut p = LogParser::new();
        let e = p.feed(&line("[12:00:00] [Render thread/WARN]: Something odd")).unwrap();
        assert_eq!(e.level, LogLevel::Warn);
        let e = p.feed(&line("2026-11-27 08:29:38 [CLIENT] [INFO] Setting user: Dev")).unwrap();
        assert_eq!(e.level, LogLevel::Info);
        let e = p.feed(&line("Starting up SoundSystem...")).unwrap();
        assert_eq!(e.level, LogLevel::Unknown);
    }

    #[test]
    fn flush_returns_partial_event() {
        let mut p = LogParser::new();
        assert!(p.feed(&line(r#"<log4j:Event level="INFO">"#)).is_none());
        assert!(p.flush().is_some());
        assert!(p.flush().is_none());
    }
}
