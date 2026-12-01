//! The `permissions` command: what each capability allows and whether it is
//! granted.
//!
//! Grants are per session. A headless process has no session, so every line
//! says `granted=no` and the summary says why. The command reads no screen
//! content and no user data, and it never mints a token.

use std::fmt::Write as _;

use curbcut_core::capability::Capability;

/// Renders one line per capability in catalog order, then one grant summary.
///
/// The order is [`Capability::ALL`], so two runs are byte-identical.
pub fn render() -> String {
    let mut out = String::new();
    for capability in Capability::ALL {
        let _ = writeln!(
            out,
            "capability={} granted=no rationale={}",
            capability.as_str(),
            capability.rationale()
        );
    }
    out.push_str("granted=none (headless run; grants are per-session and require a session)\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capability_lines(text: &str) -> Vec<&str> {
        text.lines()
            .filter(|line| line.starts_with("capability="))
            .collect()
    }

    #[test]
    fn lists_all_ten_capabilities_exactly_once_in_catalog_order() {
        let text = render();
        let lines = capability_lines(&text);
        assert_eq!(lines.len(), 10, "{text}");
        assert_eq!(lines.len(), Capability::ALL.len(), "{text}");
        for (line, capability) in lines.iter().zip(Capability::ALL) {
            let expected = format!("capability={} ", capability.as_str());
            assert!(line.starts_with(&expected), "{line}");
            assert_eq!(
                text.matches(&expected).count(),
                1,
                "{} is listed more than once: {text}",
                capability
            );
        }
    }

    #[test]
    fn every_line_carries_a_non_empty_ascii_rationale() {
        let text = render();
        for line in capability_lines(&text) {
            let rationale = line
                .split_once(" rationale=")
                .map(|(_, rationale)| rationale)
                .unwrap_or_default();
            assert!(!rationale.is_empty(), "{line}");
            assert!(rationale.is_ascii(), "{line}");
        }
        assert!(text.is_ascii(), "the audit output must be ASCII");
    }

    #[test]
    fn says_that_nothing_is_granted_without_a_session() {
        let text = render();
        assert!(
            text.contains(
                "granted=none (headless run; grants are per-session and require a session)"
            ),
            "{text}"
        );
        assert_eq!(text.matches("granted=none").count(), 1, "{text}");
    }

    #[test]
    fn output_is_byte_identical_across_runs() {
        assert_eq!(render(), render());
    }

    #[test]
    fn prints_no_screen_content() {
        let text = render();
        for content in ["CC-CANARY", "quick brown fox", "SECRET"] {
            assert!(!text.contains(content), "{content}: {text}");
        }
    }
}
