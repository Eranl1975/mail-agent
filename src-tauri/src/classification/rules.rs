/// Rules-first classification engine.
/// Rules are evaluated in priority order; first match wins.
/// AI pass is only triggered when no rule matched or confidence is low.
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

// ── Rule types ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuleType {
    Sender,        // exact match on from_addr
    Domain,        // match sender domain
    Recipient,     // match any to/cc address
    SubjectRegex,  // regex on subject (case-insensitive)
    AttachmentExt, // attachment extension
    Keyword,       // keyword in subject (allowlist — NOT body, to avoid injection surface)
    Label,         // server-side folder/label
    Exclusion,     // negate: if matches, skip all subsequent rules
    Priority,      // override urgency only
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub rule_type: RuleType,
    pub pattern: String,
    pub target_folder: String,
    pub urgency_override: Option<String>,
    pub action_flag: bool,
    pub priority: u32,
    pub enabled: bool,
}

// ── Input to the classifier ────────────────────────────────────────────────────

/// A sanitized, stripped-down message envelope for rule evaluation.
/// Body content is NOT included here — only metadata and subject.
/// This limits the prompt-injection surface of the rules engine.
#[derive(Debug, Clone)]
pub struct MessageContext {
    pub from_addr: String,
    pub to_addrs: Vec<String>,
    pub cc_addrs: Vec<String>,
    /// Subject is treated as untrusted input; regex patterns must be robust.
    pub subject: String,
    pub folder: String,
    pub attachment_exts: Vec<String>,
    pub server_labels: Vec<String>,
}

// ── Result ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassificationResult {
    pub target_folder: String,
    pub urgency: Option<String>,
    pub action_needed: bool,
    /// Rule ID that fired, or None if no rule matched
    pub matched_rule_id: Option<String>,
    /// Whether AI pass is recommended (no rule matched)
    pub needs_ai_pass: bool,
}

// ── Engine ────────────────────────────────────────────────────────────────────

pub struct RuleEngine {
    rules: Vec<Rule>,
}

impl RuleEngine {
    pub fn new(mut rules: Vec<Rule>) -> Self {
        // Sort by priority ascending (lower number = higher priority)
        rules.sort_by_key(|r| r.priority);
        RuleEngine { rules }
    }

    /// Evaluate all rules against `ctx`. Returns the first match or a default "needs AI" result.
    pub fn classify(&self, ctx: &MessageContext) -> AppResult<ClassificationResult> {
        let sender_domain = sender_domain(&ctx.from_addr);

        for rule in &self.rules {
            if !rule.enabled {
                continue;
            }
            let matched = match rule.rule_type {
                RuleType::Sender => ctx.from_addr.to_lowercase() == rule.pattern.to_lowercase(),
                RuleType::Domain => sender_domain
                    .as_deref()
                    .map(|d| d.eq_ignore_ascii_case(&rule.pattern))
                    .unwrap_or(false),
                RuleType::Recipient => ctx
                    .to_addrs
                    .iter()
                    .chain(ctx.cc_addrs.iter())
                    .any(|a| a.to_lowercase() == rule.pattern.to_lowercase()),
                RuleType::SubjectRegex => match_regex_safe(&rule.pattern, &ctx.subject)?,
                RuleType::AttachmentExt => ctx
                    .attachment_exts
                    .iter()
                    .any(|e| e.eq_ignore_ascii_case(&rule.pattern)),
                RuleType::Keyword => ctx
                    .subject
                    .to_lowercase()
                    .contains(&rule.pattern.to_lowercase()),
                RuleType::Label => ctx
                    .server_labels
                    .iter()
                    .any(|l| l.eq_ignore_ascii_case(&rule.pattern)),
                RuleType::Exclusion => {
                    // If an exclusion rule matches, skip all classification (return inbox default)
                    if match_exclusion(&rule.pattern, ctx) {
                        return Ok(ClassificationResult {
                            target_folder: ctx.folder.clone(),
                            urgency: None,
                            action_needed: false,
                            matched_rule_id: Some(rule.id.clone()),
                            needs_ai_pass: false,
                        });
                    }
                    false
                }
                RuleType::Priority => false, // handled separately below
            };

            if matched {
                return Ok(ClassificationResult {
                    target_folder: rule.target_folder.clone(),
                    urgency: rule.urgency_override.clone(),
                    action_needed: rule.action_flag,
                    matched_rule_id: Some(rule.id.clone()),
                    needs_ai_pass: false,
                });
            }
        }

        // No rule matched — recommend AI pass
        Ok(ClassificationResult {
            target_folder: ctx.folder.clone(),
            urgency: None,
            action_needed: false,
            matched_rule_id: None,
            needs_ai_pass: true,
        })
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn sender_domain(from: &str) -> Option<String> {
    from.split('@')
        .nth(1)
        .map(|d| d.trim_end_matches('>').to_string())
}

/// Match subject against a regex pattern with size limit to prevent ReDoS.
fn match_regex_safe(pattern: &str, subject: &str) -> AppResult<bool> {
    if pattern.len() > 512 {
        return Err(AppError::Validation("regex pattern too long".into()));
    }
    // Truncate subject to prevent catastrophic backtracking on adversarial inputs
    let mut end = subject.len().min(1024);
    while !subject.is_char_boundary(end) {
        end -= 1; // never cut inside a multi-byte character (e.g. Hebrew)
    }
    let subject = &subject[..end];
    let ci_pattern = format!("(?i){pattern}");
    let re =
        Regex::new(&ci_pattern).map_err(|e| AppError::Validation(format!("invalid regex: {e}")))?;
    Ok(re.is_match(subject))
}

fn match_exclusion(pattern: &str, ctx: &MessageContext) -> bool {
    // Exclusion pattern is a domain or exact sender
    let domain_match = sender_domain(&ctx.from_addr)
        .map(|d| d.eq_ignore_ascii_case(pattern))
        .unwrap_or(false);
    let sender_match = ctx.from_addr.to_lowercase() == pattern.to_lowercase();
    domain_match || sender_match
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(from: &str, subject: &str) -> MessageContext {
        MessageContext {
            from_addr: from.to_owned(),
            to_addrs: vec![],
            cc_addrs: vec![],
            subject: subject.to_owned(),
            folder: "INBOX".to_owned(),
            attachment_exts: vec![],
            server_labels: vec![],
        }
    }

    fn keyword_rule(pattern: &str, folder: &str, priority: u32) -> Rule {
        Rule {
            id: format!("rule-{priority}"),
            rule_type: RuleType::Keyword,
            pattern: pattern.to_owned(),
            target_folder: folder.to_owned(),
            urgency_override: None,
            action_flag: false,
            priority,
            enabled: true,
        }
    }

    // ── ReDoS protection ──────────────────────────────────────────────────────

    #[test]
    fn regex_pattern_over_512_chars_rejected() {
        let long_pattern = "a".repeat(513);
        let result = match_regex_safe(&long_pattern, "test");
        assert!(result.is_err(), "oversized pattern must be rejected");
    }

    #[test]
    fn regex_pattern_exactly_512_chars_accepted() {
        let pattern = "a".repeat(512);
        let result = match_regex_safe(&pattern, "test");
        assert!(result.is_ok());
    }

    #[test]
    fn regex_subject_over_1024_bytes_truncated_without_panic() {
        let subject = "x".repeat(4096);
        // Must complete without hanging or panicking
        let result = match_regex_safe("needle", &subject);
        assert!(result.is_ok());
        assert!(!result.unwrap(), "needle not in subject");
    }

    #[test]
    fn long_non_ascii_subjects_are_truncated_without_panic() {
        // One leading ASCII byte puts byte 1024 in the middle of a character
        for text in ["ש", "€", "😀"] {
            for pad in ["", "x", "xx", "xxx"] {
                let subject = format!("{pad}{}", text.repeat(1200));
                assert!(match_regex_safe(text, &subject).unwrap());
            }
        }
    }

    #[test]
    fn invalid_regex_returns_error() {
        let result = match_regex_safe("[unclosed", "test");
        assert!(result.is_err());
    }

    #[test]
    fn valid_regex_matches_correctly() {
        assert!(match_regex_safe(r"inv[o0]ice", "Invoice #1234").unwrap());
        assert!(!match_regex_safe(r"inv[o0]ice", "Newsletter").unwrap());
    }

    // ── Rule priority ordering ────────────────────────────────────────────────

    #[test]
    fn lower_priority_value_wins_over_higher() {
        let rules = vec![
            keyword_rule("urgent", "Low-Priority-Folder", 100),
            keyword_rule("urgent", "High-Priority-Folder", 1),
            keyword_rule("urgent", "Mid-Priority-Folder", 50),
        ];
        let engine = RuleEngine::new(rules);
        let result = engine
            .classify(&ctx("sender@example.com", "urgent matter"))
            .unwrap();
        assert_eq!(result.target_folder, "High-Priority-Folder");
        assert_eq!(result.matched_rule_id.unwrap(), "rule-1");
    }

    // ── Disabled rules are skipped ────────────────────────────────────────────

    #[test]
    fn disabled_rule_is_not_matched() {
        let rules = vec![Rule {
            id: "disabled".to_owned(),
            rule_type: RuleType::Keyword,
            pattern: "invoice".to_owned(),
            target_folder: "Finance".to_owned(),
            urgency_override: None,
            action_flag: false,
            priority: 1,
            enabled: false,
        }];
        let engine = RuleEngine::new(rules);
        let result = engine.classify(&ctx("a@b.com", "invoice #99")).unwrap();
        assert!(result.needs_ai_pass, "disabled rule must not match");
    }

    // ── Sender and domain rules ───────────────────────────────────────────────

    #[test]
    fn sender_rule_matches_exact_address() {
        let rules = vec![Rule {
            id: "r1".to_owned(),
            rule_type: RuleType::Sender,
            pattern: "boss@corp.com".to_owned(),
            target_folder: "Important".to_owned(),
            urgency_override: Some("high".to_owned()),
            action_flag: true,
            priority: 1,
            enabled: true,
        }];
        let engine = RuleEngine::new(rules);
        let result = engine.classify(&ctx("boss@corp.com", "Q4 report")).unwrap();
        assert_eq!(result.target_folder, "Important");
        assert_eq!(result.urgency, Some("high".to_owned()));
        assert!(result.action_needed);
    }

    #[test]
    fn sender_rule_is_case_insensitive() {
        let rules = vec![Rule {
            id: "r1".to_owned(),
            rule_type: RuleType::Sender,
            pattern: "Boss@Corp.COM".to_owned(),
            target_folder: "Important".to_owned(),
            urgency_override: None,
            action_flag: false,
            priority: 1,
            enabled: true,
        }];
        let engine = RuleEngine::new(rules);
        let result = engine.classify(&ctx("boss@corp.com", "hello")).unwrap();
        assert!(!result.needs_ai_pass);
    }

    #[test]
    fn domain_rule_matches_sender_domain() {
        let rules = vec![Rule {
            id: "r1".to_owned(),
            rule_type: RuleType::Domain,
            pattern: "newsletter.com".to_owned(),
            target_folder: "Newsletters".to_owned(),
            urgency_override: None,
            action_flag: false,
            priority: 1,
            enabled: true,
        }];
        let engine = RuleEngine::new(rules);
        let result = engine
            .classify(&ctx("news@newsletter.com", "Weekly digest"))
            .unwrap();
        assert_eq!(result.target_folder, "Newsletters");
    }

    // ── Exclusion rule short-circuits further matching ────────────────────────

    #[test]
    fn exclusion_rule_keeps_message_in_current_folder() {
        let rules = vec![
            Rule {
                id: "exclude-vip".to_owned(),
                rule_type: RuleType::Exclusion,
                pattern: "vip.com".to_owned(),
                target_folder: "".to_owned(), // ignored for exclusion
                urgency_override: None,
                action_flag: false,
                priority: 1,
                enabled: true,
            },
            keyword_rule("meeting", "Meetings", 10),
        ];
        let engine = RuleEngine::new(rules);
        // VIP sender triggers exclusion — "meeting" keyword rule must not fire
        let result = engine
            .classify(&ctx("ceo@vip.com", "meeting tomorrow"))
            .unwrap();
        assert_eq!(result.target_folder, "INBOX");
        assert!(!result.needs_ai_pass, "exclusion sets needs_ai_pass=false");
        assert_eq!(result.matched_rule_id, Some("exclude-vip".to_owned()));
    }

    // ── No match triggers AI pass ─────────────────────────────────────────────

    #[test]
    fn no_matching_rule_recommends_ai_pass() {
        let engine = RuleEngine::new(vec![keyword_rule("invoice", "Finance", 1)]);
        let result = engine.classify(&ctx("a@b.com", "hello world")).unwrap();
        assert!(result.needs_ai_pass);
        assert!(result.matched_rule_id.is_none());
    }

    // ── Attachment extension rule ─────────────────────────────────────────────

    #[test]
    fn attachment_ext_rule_matches() {
        let rules = vec![Rule {
            id: "r1".to_owned(),
            rule_type: RuleType::AttachmentExt,
            pattern: "pdf".to_owned(),
            target_folder: "Documents".to_owned(),
            urgency_override: None,
            action_flag: false,
            priority: 1,
            enabled: true,
        }];
        let engine = RuleEngine::new(rules);
        let mut c = ctx("a@b.com", "see attached");
        c.attachment_exts = vec!["pdf".to_owned()];
        let result = engine.classify(&c).unwrap();
        assert_eq!(result.target_folder, "Documents");
    }
}
