//! What configuration in code looks like, one value at a time. 12-factor III:
//! config is everything likely to vary between deploys. Each rule is a pattern
//! plus a predicate over a string literal's value — taken from the tree, so
//! where a string ends is no longer a guess.
use std::sync::OnceLock;

use regex::Regex;

use crate::checks::finding::Severity;

/// A finding before it has a file and a line.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub rule: &'static str,
    pub severity: Severity,
    pub key: String,
    pub message: String,
}

fn found(rule: &'static str, severity: Severity, key: &str, message: String) -> Found {
    Found { rule, severity, key: key.to_owned(), message }
}

/// Each pattern compiled once. A pattern that did not compile matches nothing;
/// `every_pattern_compiles` keeps that from happening.
macro_rules! pattern {
    ($name:ident, $src:expr) => {
        fn $name() -> Option<&'static Regex> {
            static CELL: OnceLock<Option<Regex>> = OnceLock::new();
            CELL.get_or_init(|| Regex::new($src).ok()).as_ref()
        }
    };
}

fn is(re: Option<&Regex>, s: &str) -> bool {
    re.is_some_and(|r| r.is_match(s))
}

// Hosts that name no deploy: standards bodies, documentation, reserved names,
// and the public package registries (a dependency's home, not a service's).
pattern!(
    not_a_deploy_host,
    r"(?i)(?:^|\.)(?:example\.(?:com|org|net)|[\w-]+\.(?:test|invalid|example|localhost)|w3\.org|json-schema\.org|schema\.org|openapis\.org|ietf\.org|rfc-editor\.org|github\.com|githubusercontent\.com|npmjs\.(?:com|org)|pypi\.org|julialang\.org|crates\.io|golang\.org|mozilla\.org|spdx\.org|opensource\.org|creativecommons\.org|wikipedia\.org|purl\.org|apache\.org|12factor\.net)$"
);
// XML namespaces and schema ids: identifiers shaped like URLs, never connected to.
pattern!(
    namespace_host,
    r"(?i)^(?:schemas\.[\w.-]+|json\.schemastore\.org|[\w-]+\.github\.io|www\.w3\.org|xmlns\.[\w.-]+)$"
);
pattern!(loopback, r"(?i)^(?:localhost|127\.\d+\.\d+\.\d+|\[?::1\]?|host\.docker\.internal)$");
// Not loopback: the unspecified address. A server binds it to listen on every
// interface, the same in every deploy; nothing connects to it.
pattern!(unspecified, r"^0\.0\.0\.0$");
pattern!(private_ip, r"^(?:10\.\d+\.\d+\.\d+|192\.168\.\d+\.\d+|172\.(?:1[6-9]|2\d|3[01])\.\d+\.\d+)$");
// A URL that opens the string: scheme, optional credentials, host, port.
pattern!(
    url,
    r#"(?i)^(?:https?|wss?|postgres(?:ql)?|redis|amqp|mongodb|grpc|mysql)://(?:[^/:"'`\s@]+(?::[^@"'`\s]*)?@)?([^/:"'`\s?#]+)(?::(\d+))?[^"'`\s]*"#
);
pattern!(bare_loopback, r"(?i)^(?:localhost|127\.0\.0\.1)(?::\d+)?$");
// One of the names this machine goes by, as a host alone: what a set of them recognises.
pattern!(loopback_name, r"(?i)^(?:localhost|127\.\d+\.\d+\.\d+|\[?::1\]?)$");
pattern!(url_credential_re, r#"://[^/:@\s"'`]+:([^@\s"'`]+)@"#);
// The key must END in the secret word: `token = …` holds one; `tokenize`,
// `TOKEN_HOST`, `token_key` and `credentials: "same-origin"` do not.
pattern!(secret_key, r"(?i)(?:secret|passw(?:or)?d|passwd|pwd|token|api[_-]?key|private[_-]?key)$");
pattern!(identifier, r"^[A-Za-z_][\w-]*$");
// A Kubernetes object's name (`registry-pull`): a key ending in `secret` that
// holds one names a Secret; its value lives in the cluster.
pattern!(object_name, r"^[a-z][a-z0-9]*(?:-[a-z][a-z0-9]*)+$");
pattern!(secret_word, r"(?i)secret$");
// A token that is a name: `ExampleBot`, a crawler's robots.txt product token, or
// a lexer's `Identifier`. Words of letters, each capitalised after the first;
// an issued token has digits or symbols, or no words in it.
pattern!(token_word, r"(?i)token$");
pattern!(word_name, r"^[A-Za-z][a-z]+(?:[A-Z][a-z]+)*$");
// A regular expression (`[A-Z][\w-]+`): a lexer's token pattern, not a token.
pattern!(regex_shaped, r"\\[wdsWDSb]|\[[^\]]*\w-\w[^\]]*\]");
pattern!(
    placeholder,
    r"(?i)^(?:__[A-Z0-9_]+__|<[^>]+>|changeme|change-me|x{4,}|\*+|redacted|dummy|placeholder|your[-_ ].*|none|null|undefined|bearer|basic)$"
);
// A value built from something else — `$VAR`, `${x}`, `{host}`, `%s`, `<x>` — is a reference.
pattern!(reference, r"\$|\{[^}]*\}|%[sd]|<[^>]+>");
pattern!(constant_name, r"^[A-Z][A-Z0-9_]+$");
pattern!(env_name_var, r#"(?:NODE_ENV|APP_ENV|ENVIRONMENT|DEPLOY_ENV|STAGE|[A-Z]+_ENV)["'\])]*$"#);
pattern!(env_name, r"^(?:production|prod|staging|stage|pilot|dev|development|local|cloud|test)$");
pattern!(env_suffix, r"(?:^|_)(?:ENV|ENVIRONMENT|STAGE)$");
pattern!(lax_mode, r"(?i)^(?:dev|development|local|test)$");
pattern!(endpoint_like, r"://|^localhost\b|^127\.|^0\.0\.0\.0|^[\w-]+(?:\.[\w-]+)+:\d+$");

/// What kind of host an endpoint names, or None when it names no deploy.
pub struct Classifier(Option<Regex>);

impl Classifier {
    pub fn new(own_domains: &[String]) -> Classifier {
        let alternatives: Vec<String> = own_domains.iter().map(|d| regex::escape(d)).collect();
        let own = (!alternatives.is_empty())
            .then(|| Regex::new(&format!("(?i)(?:^|\\.)(?:{})$", alternatives.join("|"))).ok())
            .flatten();
        Classifier(own)
    }

    fn classify(&self, host: &str, port: Option<&str>) -> Option<(&'static str, Severity)> {
        if is(loopback(), host) {
            return Some(("loopback", Severity::Medium));
        }
        if is(unspecified(), host) {
            return Some(("unspecified-address", Severity::Medium));
        }
        if is(private_ip(), host) {
            return Some(("private-ip", Severity::High));
        }
        if is(namespace_host(), host) || is(not_a_deploy_host(), host) {
            return None;
        }
        // `http://x` is a URL-parsing base, not a service; `http://db:5432` is one.
        if !host.contains('.') {
            return port.map(|_| ("service", Severity::Medium));
        }
        if self.0.as_ref().is_some_and(|own| own.is_match(host)) {
            return Some(("own", Severity::High));
        }
        Some(("vendor", Severity::Low))
    }
}

/// An endpoint at the start of a string's value.
pub fn endpoint(value: &str, classifier: &Classifier) -> Option<Found> {
    if let Some(m) = url().and_then(|r| r.captures(value)) {
        let whole = m.get(0)?.as_str();
        let host = m.get(1)?.as_str();
        if is(reference(), host) {
            return None;
        }
        let (kind, severity) = classifier.classify(host, m.get(2).map(|p| p.as_str()))?;
        return Some(found("endpoint-literal", severity, whole, format!("{kind} endpoint in code: {whole}")));
    }
    is(bare_loopback(), value)
        .then(|| found("endpoint-literal", Severity::Medium, value, format!("loopback address in code: {value}")))
}

/// One of the names of this machine, alone: `localhost`, `127.0.0.1`, `[::1]`.
pub fn is_loopback_name(value: &str) -> bool {
    is(loopback_name(), value)
}

/// Credentials inside a URL: `postgres://user:pass@host`.
pub fn url_credential(value: &str) -> Option<Found> {
    let secret = url_credential_re().and_then(|r| r.captures(value))?.get(1)?.as_str();
    (!is(placeholder(), secret) && !is(reference(), secret)).then(|| {
        found("credential-literal", Severity::High, "url-credential", "credentials embedded in a URL".to_owned())
    })
}

/// A literal assigned to a name that ends in a secret word.
pub fn assigned_secret(key: &str, value: &str) -> Option<Found> {
    if !is(identifier(), key) || !is(secret_key(), key) || value.chars().count() < 4 {
        return None;
    }
    if is(placeholder(), value) || is(reference(), value) || is(constant_name(), value) {
        return None;
    }
    if is(regex_shaped(), value) || (is(secret_word(), key) && is(object_name(), value)) {
        return None;
    }
    if is(token_word(), key) && is(word_name(), value) {
        return None;
    }
    // More than two words is prose: a message, not a value.
    if value.split_whitespace().count() > 2 {
        return None;
    }
    let message = format!("{key} is assigned a literal ({})", mask(value));
    Some(found("credential-literal", Severity::High, key, message))
}

fn mask(value: &str) -> String {
    let n = value.chars().count();
    if n <= 4 { "****".to_owned() } else { format!("{}…({n} chars)", value.chars().take(2).collect::<String>()) }
}

/// An environment read whose fallback is a deploy-specific value.
pub fn env_default(name: &str, value: &str) -> Option<Found> {
    if is(env_suffix(), name) && is(lax_mode(), value) {
        let message =
            format!("{name} falls back to \"{value}\": a deploy that forgets it runs in {value} mode (fail-open)");
        return Some(found("env-default", Severity::Medium, name, message));
    }
    let looks_endpoint = is(endpoint_like(), value);
    let credential =
        is(secret_key(), name) && !value.is_empty() && !is(placeholder(), value) && !is(reference(), value);
    if !looks_endpoint && !credential {
        return None;
    }
    let (severity, what) = if credential {
        (Severity::High, "a literal credential".to_owned())
    } else {
        (Severity::Medium, format!("\"{value}\""))
    };
    let message = format!("{name} falls back to {what} when unset; a missing setting should fail, not guess");
    Some(found("env-default", severity, name, message))
}

/// Code that branches on the NAME of an environment: per-deploy values, not a
/// code path per environment. `side` is a comparison's other operand, as written.
pub fn env_name_branch(side: &str, value: &str) -> Option<Found> {
    (is(env_name(), value) && is(env_name_var(), side)).then(|| {
        let message =
            format!("branches on the environment name \"{value}\"; prefer a setting for the behaviour itself");
        found("env-name-branch", Severity::Low, value, message)
    })
}

#[cfg(test)]
pub(super) fn every_pattern() -> Vec<Option<&'static Regex>> {
    vec![
        not_a_deploy_host(),
        namespace_host(),
        loopback(),
        unspecified(),
        loopback_name(),
        object_name(),
        secret_word(),
        regex_shaped(),
        private_ip(),
        url(),
        bare_loopback(),
        url_credential_re(),
        secret_key(),
        identifier(),
        placeholder(),
        reference(),
        constant_name(),
        env_name_var(),
        env_name(),
        env_suffix(),
        lax_mode(),
        endpoint_like(),
    ]
}
