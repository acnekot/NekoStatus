//! Small text helpers shared by several crates (no regex, no allocations
//! beyond what is necessary).

/// Truncate `s` in place to at most `max` Unicode scalar values.
pub fn truncate_chars(s: &mut String, max: usize) {
    if let Some((idx, _)) = s.char_indices().nth(max) {
        s.truncate(idx);
    }
}

/// Return a truncated copy of `s`.
pub fn truncated(s: &str, max: usize) -> String {
    let mut out = s.to_owned();
    truncate_chars(&mut out, max);
    out
}

/// Case-insensitive wildcard match. `*` matches any run (including empty),
/// `?` matches exactly one character. Everything else is literal.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_basics() {
        assert!(wildcard_match("com.1password.*", "com.1password.1password"));
        assert!(wildcard_match("*bank*", "China Merchants Bank"));
        assert!(wildcard_match("COM.Apple.Safari", "com.apple.safari"));
        assert!(wildcard_match("a?c", "abc"));
        assert!(wildcard_match("*", ""));
        assert!(!wildcard_match("com.apple.*", "com.google.chrome"));
        assert!(!wildcard_match("code", "vscode"));
        assert!(wildcard_match("*无痕*", "新标签页 - 无痕模式"));
    }

    #[test]
    fn truncation_is_char_safe() {
        let mut s = "猫猫猫猫".to_string();
        truncate_chars(&mut s, 2);
        assert_eq!(s, "猫猫");
        let mut short = "ab".to_string();
        truncate_chars(&mut short, 10);
        assert_eq!(short, "ab");
    }
}
