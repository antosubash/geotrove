//! Turns HTML that strangers wrote into plain text.
//!
//! It reads the tags one after the other and lays nothing out. A layout, such as that of a table, can turn a small text
//! into gigabytes.

use std::cell::RefCell;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts};

/// How much HTML is read. A dataset keeps far less.
const LONGEST_HTML: usize = 50_000;

/// Text without its HTML, one line per paragraph or list entry.
pub fn plain(html: &str) -> String {
    let html = &html[..html.floor_char_boundary(LONGEST_HTML)];
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(html));

    let tokenizer = Tokenizer::new(Text::default(), TokenizerOpts::default());
    // It only pauses for scripts, and `Text` never asks for that.
    let _ = tokenizer.feed(&input);
    tokenizer.end();

    tokenizer.sink.0.into_inner().text
}

/// What stands between two words. The larger one wins.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Gap {
    #[default]
    None,
    Space,
    Line,
    Paragraph,
}

#[derive(Default)]
struct Written {
    text: String,
    gap: Gap,
    /// Inside a script or a style sheet.
    is_hidden: bool,
    /// Inside `<pre>`, where a line break counts.
    is_pre: bool,
}

impl Written {
    fn leave(&mut self, gap: Gap) {
        self.gap = self.gap.max(gap);
    }

    fn write(&mut self, characters: &str) {
        for character in characters.chars() {
            if character.is_whitespace() || character.is_control() {
                let is_break = self.is_pre && character == '\n';
                self.leave(if is_break { Gap::Line } else { Gap::Space });
                continue;
            }
            let gap = std::mem::take(&mut self.gap);
            if !self.text.is_empty() {
                self.text.push_str(match gap {
                    Gap::None => "",
                    Gap::Space => " ",
                    Gap::Line => "\n",
                    Gap::Paragraph => "\n\n",
                });
            }
            self.text.push(character);
        }
    }
}

/// The tokenizer hands out its tokens through a shared reference.
#[derive(Default)]
struct Text(RefCell<Written>);

impl TokenSink for Text {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut written = self.0.borrow_mut();
        match token {
            Token::CharacterTokens(characters) if !written.is_hidden => written.write(&characters),
            Token::TagToken(Tag { kind, name, .. }) => match &*name {
                "script" | "style" => {
                    written.is_hidden = kind == TagKind::StartTag;
                    if written.is_hidden {
                        // What looks like a tag in there is none.
                        return TokenSinkResult::RawData(RawKind::Rawtext);
                    }
                }
                // People also write two of them for a new paragraph.
                "br" if written.gap >= Gap::Line => written.leave(Gap::Paragraph),
                "br" | "div" | "li" | "tr" | "dt" | "dd" | "section" | "article" | "header" | "footer" | "main"
                | "aside" | "address" | "figure" | "figcaption" | "caption" => written.leave(Gap::Line),
                "pre" => {
                    written.is_pre = kind == TagKind::StartTag;
                    written.leave(Gap::Paragraph);
                }
                "p" | "ul" | "ol" | "dl" | "table" | "blockquote" | "hr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    written.leave(Gap::Paragraph)
                }
                "td" | "th" => written.leave(Gap::Space),
                _ => {}
            },
            _ => {}
        }

        TokenSinkResult::Continue
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn keeps_the_text_and_its_lines() {
        for (html, text) in [
            ("no tags", "no tags"),
            (
                "<p>First &amp;&nbsp; <b>be</b>st.</p>\n<p>Second</p>",
                "First & best.\n\nSecond",
            ),
            ("one<br>two<br/><br/>three", "one\ntwo\n\nthree"),
            ("<ul><li>a</li><li><p>b</p></li></ul>", "a\n\nb"),
            (
                "<table><tr><th>x</th><td>1</td></tr><tr><td>y</td></tr></table>",
                "x 1\ny",
            ),
            ("a<script>if (1 < 2) '<p>'</script>b<style>p {}</style><!-- c -->", "ab"),
            ("<pre>a\nb  c</pre>d\ne", "a\nb c\n\nd e"),
            ("<figcaption>a</figcaption><header>b</header>", "a\nb"),
            ("nul\0 and 2 < 3", "nul and 2 < 3"),
            ("cut <a href=", "cut"),
            ("", ""),
        ] {
            assert_eq!(plain(html), text, "{html}");
        }
    }

    #[test]
    fn hostile_html_costs_little() {
        let attributes = (0..20_000).map(|number| format!(" a{number}")).collect::<String>();
        for html in [
            format!("<table>{}", "<tr><td rowspan=9999>x".repeat(5_000)),
            format!("<table><tr><td>{}{}", "x".repeat(20_000), "<tr><td>y".repeat(5_000)),
            format!("{}<pre>{}", "<dl><dd>".repeat(3_000), "x\n".repeat(13_000)),
            "<div>".repeat(1_000_000),
            "<".repeat(1_000_000),
            "&".repeat(1_000_000),
            format!("<p{attributes}>"),
        ] {
            let started = Instant::now();
            let text = plain(&html);
            assert!(text.len() <= html.len(), "{}", text.len());
            assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        }
    }
}
