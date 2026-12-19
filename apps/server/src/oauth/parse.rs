/// Extract the first https login URL from CLI output, including OSC-8 hyperlinks.
pub fn login_url(text: &str) -> Option<String> {
    osc8_https_url(text).or_else(|| plain_https_url(text))
}

pub fn login_url_ready(text: &str) -> Option<String> {
    let url = login_url(text)?;
    url_terminated(text, &url).then_some(url)
}

fn osc8_https_url(text: &str) -> Option<String> {
    let mut rest = text;
    while let Some(start) = rest.find("\u{1b}]8;") {
        rest = &rest[start + 4..];
        let Some(semi) = rest.find(';') else {
            return None;
        };
        rest = &rest[semi + 1..];
        let end = rest.find(['\u{7}', '\u{1b}']).unwrap_or(rest.len());
        if let Some(url) = https_url(&rest[..end]) {
            return Some(url);
        }
        rest = &rest[end..];
    }
    None
}

fn plain_https_url(text: &str) -> Option<String> {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .find_map(|word| {
            https_url(word.trim_matches(|c: char| matches!(c, '"' | '\'' | ')' | ']')))
        })
}

fn https_url(word: &str) -> Option<String> {
    let start = word.find("https://")?;
    let raw = &word[start..];
    let end = raw
        .find(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>'))
        .unwrap_or(raw.len());
    let url = raw[..end].trim_end_matches(['.', ',', ';']);
    (url.len() > "https://".len()).then(|| url.to_string())
}

fn url_terminated(text: &str, url: &str) -> bool {
    let Some(at) = text.find(url) else {
        return false;
    };
    text[at + url.len()..]
        .chars()
        .next()
        .is_some_and(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | ')' | ']'))
}

#[cfg(test)]
mod tests {
    use super::{login_url, login_url_ready};

    #[test]
    fn reads_plain_and_osc8_login_urls() {
        assert_eq!(
            login_url("visit:\n  https://accounts.google.com/o/oauth2/auth?state=abc\n").as_deref(),
            Some("https://accounts.google.com/o/oauth2/auth?state=abc")
        );
        let osc = "If the browser didn't open, visit:\n\u{1b}]8;;https://claude.ai/oauth/authorize?x=1\u{1b}\\";
        assert_eq!(
            login_url(osc).as_deref(),
            Some("https://claude.ai/oauth/authorize?x=1")
        );
    }

    #[test]
    fn reads_claude_bel_terminated_osc8_urls() {
        let text = "If the browser didn't open, visit:\n\u{1b}]8;;https://claude.ai/oauth/authorize?short\u{7}https://claude.ai/oauth/authorize?short\u{1b}]8;;\u{7}\nPaste code here if prompted > ";
        assert_eq!(
            login_url(text).as_deref(),
            Some("https://claude.ai/oauth/authorize?short")
        );
        assert!(login_url_ready(text).is_some());
        assert!(login_url_ready("visit https://claude.ai/oauth/authorize?par").is_none());
    }
}
