//! Removes secrets from text before it is stored. What only looks like one is hidden too:
//! this text is kept for long and shown to many agents, so that mistake is the better one.

use std::sync::LazyLock;

use regex::{Captures, Regex};

const HIDDEN: &str = "[hidden]";

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the pattern is valid")
}

/// Secrets that can be told by how they begin.
static KNOWN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)
        -----BEGIN\ [A-Z\ ]*PRIVATE\ KEY-----[\s\S]*?(?:-----END[^-]*-----|\z)
        | \bsk-[A-Za-z0-9_-]{16,} | \b[rs]k_(?:live|test)_[A-Za-z0-9]{8,} | \bwhsec_[A-Za-z0-9+/=]{16,}
        | \bgh[pousr]_[A-Za-z0-9]{20,} | \bgithub_pat_[A-Za-z0-9_]{20,} | \bgl[a-z]{2,6}-[A-Za-z0-9_-]{16,}
        | \bA(?:KIA|SIA)[0-9A-Z]{16}\b | \bAIza[A-Za-z0-9_-]{30,} | \bGOCSPX-[A-Za-z0-9_-]{16,} | \bya29\.[A-Za-z0-9_-]{16,}
        | \bx(?:ox[a-z]|app)-[A-Za-z0-9-]{10,} | \bhooks\.slack\.com/services/[A-Za-z0-9/]+
        | \b(?:npm|hf|shpat|shpss|dop_v1|lin_api|ntn|phx)_[A-Za-z0-9]{20,} | \bSG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}
        | \bAGE-SECRET-KEY-[A-Z0-9]{20,} | \b[0-9]{8,10}:[A-Za-z0-9_-]{35}
        | \beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]+",
    )
});

/// Code that says a secret follows. The name stays, so the text still makes sense.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?xi)
        ( (?:password|passwd|secret|token|api[_-]?key|access[_-]?key)[a-z_]*["']?\s*[:=]\s*["']?
        | \b(?:bearer|basic)\s+
        | ://[^/\s:@]+: )
        [^\s"'@]{6,}"#,
    )
});

/// Sentences that say the same: "the password is …".
static SPOKEN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?xi)
        ( (?:password|passwd|passphrase|passcode|secret|token|api\ key|access\ key|პაროლ\p{L}*|გასაღებ\p{L}*|ტოკენ\p{L}*)
          (?:\s+(?:is|was|are|არის))? \s*[:=]? \s+ ["'`“„]? )
        ([^\s"'`“”]{6,})"#,
    )
});

static LONG: LazyLock<Regex> = LazyLock::new(|| pattern(r"[A-Za-z0-9+=]{28,}"));

pub fn redact(text: &str) -> String {
    let text = KNOWN.replace_all(text, HIDDEN);
    let text = NAMED.replace_all(&text, format!("${{1}}{HIDDEN}"));
    let text = SPOKEN.replace_all(&text, |found: &Captures| {
        if is_password(&found[2]) { format!("{}{HIDDEN}", &found[1]) } else { found[0].to_owned() }
    });
    LONG.replace_all(&text, |found: &Captures| if is_random(&found[0]) { HIDDEN.into() } else { found[0].to_owned() }).into_owned()
}

/// Whether a word after "password" is one, and not simply the next word of the sentence.
fn is_password(word: &str) -> bool {
    let has_digit = word.contains(|c: char| c.is_ascii_digit());
    has_digit && !word.contains('/') && (word.contains(char::is_alphabetic) || word.chars().all(|c| c.is_ascii_digit()))
}

fn is_random(word: &str) -> bool {
    let count = |kind: fn(&char) -> bool| word.chars().filter(kind).count();
    let is_mixed = count(char::is_ascii_uppercase) > 1 && count(char::is_ascii_lowercase) > 1 && count(char::is_ascii_digit) > 2;
    // A Git commit has 40 of these.
    is_mixed || word.len() > 40 && word.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn hides_secrets_and_keeps_the_rest() {
        for (text, expected) in [
            ("curl -H 'Authorization: Bearer abcdef123456789'", "curl -H 'Authorization: Bearer [hidden]'"),
            ("export API_KEY=abcdef12345 && run", "export API_KEY=[hidden] && run"),
            ("DB_PASSWORD='hunter22'", "DB_PASSWORD='[hidden]'"),
            ("psql postgres://me:hunter22@db/app", "psql postgres://me:[hidden]@db/app"),
            ("-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY----- ok", "[hidden] ok"),
            ("The admin password is hunter22 for now", "The admin password is [hidden] for now"),
            ("ადმინის პაროლია hunter22", "ადმინის პაროლია [hidden]"),
            ("პაროლი არის „hunter22“", "პაროლი არის „[hidden]“"),
        ] {
            assert_eq!(redact(text), expected);
        }
    }

    /// Put together here, so that no scanner takes this file for a leak.
    #[test]
    fn knows_keys_by_how_they_begin() {
        let letters = "abcdefghijklmnopqrstuvwxyzabcdefghijk";
        for start in ["sk-ant-", "sk_live_", "rk_test_", "ghp_", "glpat-", "xoxb-", "xapp-", "npm_", "hf_", "GOCSPX-", "123456789:"] {
            let key = format!("{start}{}", &letters[..35]);
            assert_eq!(redact(&format!("use {key} now")), "use [hidden] now", "{start}");
        }
    }

    #[test]
    fn hides_what_looks_random() {
        assert_eq!(redact(&format!("the value is {}.", "Zx9".repeat(10))), "the value is [hidden].");
        assert_eq!(redact(&"0af3".repeat(16)), "[hidden]");
    }

    #[test]
    fn keeps_what_only_mentions_secrets() {
        for text in [
            &"0af3".repeat(10),
            "src/components/VeryLongComponentNameWithoutEnd2.tsx",
            "npm test -- --token-count",
            "The token is stored in the Keychain, and the password field has 2 rows",
            "Refresh token src/auth2.ts",
            "The access token expires after 15 minutes",
            "შეასწორე password ველი",
            "პაროლის ველი 2 ადგილას ჩანს",
        ] {
            assert_eq!(redact(text), *text);
        }
    }
}
