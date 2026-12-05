use crate::model::DebugEvent;
use regex::Regex;
use std::sync::OnceLock;

/// Scrubs credentials, bearer tokens, Telegram API hashes, and partial phone numbers
/// before persisting logs to disk, rendering in the realtime UI, or exporting diagnostic bundles.
pub struct LogRedactor {
    bearer_rx: Regex,
    api_hash_rx: Regex,
    session_rx: Regex,
    bot_token_rx: Regex,
    phone_rx: Regex,
}

impl LogRedactor {
    pub fn global() -> &'static Self {
        static INSTANCE: OnceLock<LogRedactor> = OnceLock::new();
        INSTANCE.get_or_init(|| Self {
            bearer_rx: Regex::new(r"(?i)(Bearer\s+)[A-Za-z0-9._\-=/+]{12,}").expect("valid bearer regex"),
            api_hash_rx: Regex::new(r#"(?i)((?:api_?hash|client_?secret)["'\s:=]+)([a-f0-9]{16,64})"#)
                .expect("valid api_hash regex"),
            session_rx: Regex::new(r#"(?i)((?:session(?:_?(?:user|uploader|string|str))?|StringSession)["'\s:=]+)([A-Za-z0-9+/=_\-]{20,})"#)
                .expect("valid session regex"),
            bot_token_rx: Regex::new(r"\b\d{7,12}:[A-Za-z0-9_-]{25,}\b").expect("valid bot token regex"),
            phone_rx: Regex::new(r"\+(\d{2,3})(\d{4,9})(\d{2})\b").expect("valid phone regex"),
        })
    }

    pub fn redact_str(&self, input: &str) -> String {
        let s1 = self.bearer_rx.replace_all(input, "${1}[REDACTED_BEARER]");
        let s2 = self.api_hash_rx.replace_all(&s1, "${1}[REDACTED_API_HASH]");
        let s3 = self.session_rx.replace_all(&s2, "${1}[REDACTED_SESSION]");
        let s4 = self.bot_token_rx.replace_all(&s3, "[REDACTED_BOT_TOKEN]");
        self.phone_rx.replace_all(&s4, "+${1}******${3}").into_owned()
    }

    pub fn sanitize_event(&self, ev: &mut DebugEvent) {
        ev.message = self.redact_str(&ev.message);
        for v in ev.context.values_mut() {
            if let Some(s) = v.as_str() {
                *v = serde_json::Value::String(self.redact_str(s));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_tokens_secrets_and_phones() {
        let r = LogRedactor::global();
        let raw = "Authorization: Bearer abcdef1234567890XYZ api_hash=0123456789abcdef0123456789abcdef bot=123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw tel=+5511987654321";
        let clean = r.redact_str(raw);
        assert!(!clean.contains("abcdef1234567890XYZ"));
        assert!(!clean.contains("0123456789abcdef0123456789abcdef"));
        assert!(!clean.contains("AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw"));
        assert!(clean.contains("+55******21"));
        assert!(!clean.contains("9876543"));
    }
}
