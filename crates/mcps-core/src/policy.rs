use globset::Glob;

use crate::{
    error::{CoreError, Result},
    types::{AccessMode, ApproverRole, Role, Rule, RuleAction, User},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyDecision {
    pub action: RuleAction,
    pub approver_role: ApproverRole,
    pub note: Option<String>,
}

pub fn user_can_access(user: &User, mode: AccessMode, allowed_groups: &[String]) -> bool {
    if user.disabled {
        return false;
    }
    if user.role == Role::Admin {
        return true;
    }
    match mode {
        AccessMode::Everyone => true,
        AccessMode::Admins => false,
        AccessMode::Groups => user
            .groups
            .iter()
            .any(|g| allowed_groups.iter().any(|allowed| allowed == g)),
    }
}

pub fn evaluate_rules(
    rules: &[Rule],
    user: &User,
    server_slug: &str,
    tool_name: &str,
    is_destructive: bool,
) -> Result<PolicyDecision> {
    let mut best: Option<PolicyDecision> = None;

    for rule in rules {
        if !rule_matches_user(rule, user) {
            continue;
        }
        if rule.destructive_only && !is_destructive {
            continue;
        }
        if !glob_matches(&rule.server_glob, server_slug)? {
            continue;
        }
        if !glob_matches(&rule.tool_glob, tool_name)? {
            continue;
        }

        let candidate = PolicyDecision {
            action: rule.action,
            approver_role: rule.approver_role,
            note: (!rule.note.is_empty()).then(|| rule.note.clone()),
        };

        best = Some(match best {
            None => candidate,
            Some(current) => pick_stricter(current, candidate),
        });
    }

    Ok(best.unwrap_or(PolicyDecision {
        action: RuleAction::Allow,
        approver_role: ApproverRole::SelfOrAdmin,
        note: None,
    }))
}

pub fn validate_glob(pattern: &str) -> Result<()> {
    Glob::new(pattern)
        .map(|_| ())
        .map_err(|e| CoreError::InvalidGlob {
            pattern: pattern.to_owned(),
            message: e.to_string(),
        })
}

fn glob_matches(pattern: &str, value: &str) -> Result<bool> {
    let matcher = Glob::new(pattern)
        .map_err(|e| CoreError::InvalidGlob {
            pattern: pattern.to_owned(),
            message: e.to_string(),
        })?
        .compile_matcher();
    Ok(matcher.is_match(value))
}

fn rule_matches_user(rule: &Rule, user: &User) -> bool {
    let role_ok = rule.target_role == "*" || rule.target_role == user.role.as_str();
    let group_ok = match &rule.target_group {
        None => true,
        Some(group) if group.is_empty() => true,
        Some(group) => user.groups.iter().any(|g| g == group),
    };
    role_ok && group_ok
}

fn pick_stricter(a: PolicyDecision, b: PolicyDecision) -> PolicyDecision {
    let b_strictly_higher = action_rank(b.action) > action_rank(a.action);
    let b_stricter_approver = action_rank(b.action) == action_rank(a.action)
        && b.action == RuleAction::Ask
        && b.approver_role == ApproverRole::Admin;
    if b_strictly_higher || b_stricter_approver {
        b
    } else {
        a
    }
}

fn action_rank(action: RuleAction) -> u8 {
    match action {
        RuleAction::Allow => 0,
        RuleAction::Ask => 1,
        RuleAction::Deny => 2,
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;

    fn sample_user(role: Role, groups: Vec<&str>) -> User {
        User {
            id: Uuid::new_v4(),
            email: "user@example.com".to_owned(),
            name: "User".to_owned(),
            role,
            groups: groups.into_iter().map(str::to_owned).collect(),
            auth_source: "cloudflare".to_owned(),
            external_id: None,
            disabled: false,
            created_at: Utc::now(),
            last_seen: None,
        }
    }

    #[test]
    fn deny_overrides_ask_and_allow() {
        let user = sample_user(Role::Member, vec!["eng"]);
        let rules = vec![
            Rule {
                id: Uuid::new_v4(),
                target_role: "*".to_owned(),
                target_group: None,
                server_glob: "polar".to_owned(),
                tool_glob: "refund_*".to_owned(),
                destructive_only: false,
                action: RuleAction::Ask,
                approver_role: ApproverRole::Admin,
                note: "ask".to_owned(),
                created_at: Utc::now(),
            },
            Rule {
                id: Uuid::new_v4(),
                target_role: "member".to_owned(),
                target_group: Some("eng".to_owned()),
                server_glob: "polar".to_owned(),
                tool_glob: "refund_*".to_owned(),
                destructive_only: false,
                action: RuleAction::Deny,
                approver_role: ApproverRole::Admin,
                note: "blocked".to_owned(),
                created_at: Utc::now(),
            },
        ];

        let decision = evaluate_rules(&rules, &user, "polar", "refund_order", true).unwrap();
        assert_eq!(decision.action, RuleAction::Deny);
    }

    #[test]
    fn rbac_filters_groups_and_admins() {
        let admin = sample_user(Role::Admin, vec![]);
        let eng = sample_user(Role::Member, vec!["eng"]);
        let design = sample_user(Role::Member, vec!["design"]);

        assert!(user_can_access(&admin, AccessMode::Admins, &[]));
        assert!(!user_can_access(&eng, AccessMode::Admins, &[]));
        assert!(user_can_access(
            &eng,
            AccessMode::Groups,
            &["eng".to_owned()]
        ));
        assert!(!user_can_access(
            &design,
            AccessMode::Groups,
            &["eng".to_owned()]
        ));
    }
}
