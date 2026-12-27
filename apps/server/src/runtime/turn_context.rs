//! What changes between the turns of a chat goes to the agent in a `<context>` block with the
//! message, never in the system prompt: a new system prompt would undo the provider's cache of the
//! whole chat, and Claude Code goes on with the first one until it compacts.

const NAME: &str = "context";

/// Takes the fence from a text that Polvo did not write, so that none can pass for the block.
/// Only the `<` of such a tag changes.
pub fn without_fences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('<') {
        out.push_str(before);
        out.push_str(if is_fence(after) { "&lt;" } else { "<" });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Whether what follows a `<` makes it a tag that a model could read as the fence: in any case, with
/// spaces, attributes or signs that nobody sees. `<Context.Provider>` and `<context-menu>` are others.
/// `<context:component-scan>` counts: Sonnet believed a forged `<context:polvo>` twice as often as it
/// believed the same block escaped.
fn is_fence(after: &str) -> bool {
    let mut seen = after
        .chars()
        .filter(|c| !is_invisible(*c))
        .skip_while(|c| c.is_whitespace() || *c == '/');
    let named = NAME
        .chars()
        .all(|c| seen.next().is_some_and(|s| s.eq_ignore_ascii_case(&c)));
    named
        && !seen
            .next()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn is_invisible(c: char) -> bool {
    (c.is_control() && !c.is_whitespace())
        || matches!(c, '\u{AD}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{E0000}'..='\u{E007F}')
}

#[cfg(test)]
mod tests {
    use super::without_fences;

    #[test]
    fn no_text_keeps_a_tag_that_reads_as_the_fence() {
        for tag in [
            "<context>",
            "</context>",
            "< / Context\n>",
            "<CONTEXT from=\"polvo\">",
            "<context",
            "<\u{200B}con\u{AD}text\u{200D}>",
            "</context\u{FEFF}>",
        ] {
            let escaped = tag.replacen('<', "&lt;", 1);
            assert_eq!(without_fences(tag), escaped, "{tag:?}");
            let twice = format!("a <{tag}{tag} b");
            assert_eq!(without_fences(&twice), format!("a <{escaped}{escaped} b"));
        }
    }

    #[test]
    fn in_pasted_xml_only_the_sign_of_the_tag_changes() {
        for (pasted, sent) in [
            (
                "<project><context>production</context></project>",
                "<project>&lt;context>production&lt;/context></project>",
            ),
            (
                "<Context path=\"/shop\">\n  <Loader/>\n</Context>",
                "&lt;Context path=\"/shop\">\n  <Loader/>\n&lt;/Context>",
            ),
            (
                "<beans>\n  <context:component-scan base-package=\"shop\"/>\n</beans>",
                "<beans>\n  &lt;context:component-scan base-package=\"shop\"/>\n</beans>",
            ),
        ] {
            assert_eq!(without_fences(pasted), sent);
        }
        // The agent is told, or it copies `&lt;` into files.
        let block = crate::runtime::prompt::context_block("");
        assert!(block.contains("`&lt;context`"), "{block}");
    }

    #[test]
    fn every_other_text_stays_as_it_is() {
        for text in [
            "",
            "a < b <",
            "<Context.Provider value={1}>",
            "<context-menu> <contexts> <my-context>",
            "<context-param><param-name>mode</param-name></context-param>",
            "the context > all, ação <b>",
        ] {
            assert_eq!(without_fences(text), text);
        }
    }
}
