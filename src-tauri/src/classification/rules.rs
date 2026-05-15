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
                RuleType::Domain => {
                    sender_domain
                        .as_deref()
                        .map(|d| d.eq_ignore_ascii_case(&rule.pattern))
                        .unwrap_or(false)
                }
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
    from.split('@').nth(1).map(|d| d.trim_end_matches('>').to_string())
}

/// Match subject against a regex pattern with size limit to prevent ReDoS.
fn match_regex_safe(pattern: &str, subject: &str) -> AppResult<bool> {
    if pattern.len() > 512 {
        return Err(AppError::Validation("regex pattern too long".into()));
    }
    // Truncate subject to prevent catastrophic backtracking on adversarial inputs
    let subject = if subject.len() > 1024 {
        &subject[..1024]
    } else {
        subject
    };
    let re = Regex::new(pattern)
        .map_err(|e| AppError::Validation(format!("invalid regex: {e}")))?;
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
