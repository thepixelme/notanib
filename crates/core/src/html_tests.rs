use super::*;
use crate::markdown::highlight;
use proptest::prelude::*;

#[track_caller]
fn is(html: &str, markdown: &str) {
    assert_eq!(to_markdown(html).as_deref(), Some(markdown), "{html}");
}

#[test]
fn styles_go_around_their_words() {
    is("a <b>bold</b> <i>word</i>", "a **bold** *word*");
    is("<b>a </b>b", "**a** b");
    is("<b>a <i>b</i></b>", "**a *b***");
    is("<i>a</i><i>b</i>", "*ab*");
    // Marks that would touch a letter and a sign.
    is("<b>Note:</b>this", "**Note**:this");
    is("a<b>(b)</b>", "a(**b)**");
    is(
        "<s>a</s> <u>b</u> <mark>c</mark> x<sup>2</sup>",
        "~~a~~ <u>b</u> <mark>c</mark> x<sup>2</sup>",
    );
    is("<code>a * `b`</code>", "`` a * `b` ``");
    // Crossed in the file, and in order here.
    is("<b>a<i>b</b>c</i>", "**a*b***c");
}

#[test]
fn styles_are_read_from_css_too() {
    // As Google Docs writes them, all of it in a bold that isn't one.
    is(
        r#"<meta charset='utf-8'><b style="font-weight:normal;" id="docs-internal-guid-1"><p dir="ltr"><span style="font-weight:400;white-space:pre-wrap;">One </span><span style="font-weight:700;">two</span><span style="font-style:italic"> three</span></p><p><a href="https://a.b/" style="text-decoration:none;"><span style="color:#1155cc;text-decoration:underline;">link</span></a></p></b>"#,
        "One **two** *three*\n\n[link](https://a.b/)",
    );
}

#[test]
fn styles_are_read_from_classes() {
    // As a Mac writes formatted text that isn't from the web.
    is(
        "<head><style type=\"text/css\">\np.p1 {margin: 0.0px 0.0px 0.0px 0.0px; font: 12.0px Helvetica}\nspan.s1 {text-decoration: underline}\n</style></head><body>\n<p class=\"p1\"><b>One</b> <span class=\"s1\">two</span></p>\n<p class=\"p1\">three</p>\n<p class=\"p2\"><br></p>\n<p class=\"p1\">four</p>\n</body>",
        "**One** <u>two</u>\nthree\n\nfour",
    );
}

#[test]
fn blocks_stand_apart() {
    is(
        "<h1><b>Title</b></h1><p>One\n two</p><h2>Part</h2><p>three<br>four</p><hr><blockquote><p>a</p><p>b</p></blockquote>",
        "# Title\n\nOne two\n\n## Part\n\nthree\nfour\n\n---\n\n> a\n>\n> b",
    );
    is(
        "<div>a</div><div>b</div><div><br></div><div><b>c</b></div>",
        "a\nb\n\n**c**",
    );
    is(
        "<pre><code class=\"language-rust\">fn a() {\n    *b;\n}\n</code></pre>",
        "```rust\nfn a() {\n    *b;\n}\n```",
    );
}

#[test]
fn lists_keep_their_depth() {
    is(
        "<ul><li>a<ul><li>b</li></ul></li><li><p>c</p></li></ul>",
        "- a\n  - b\n- c",
    );
    is(
        "<ol start=3><li>a<ul><li>b</li></ul><li>c</ol>",
        "3. a\n   - b\n4. c",
    );
    // A list beside its item.
    is("<ul><li>a</li><ul><li>b</li></ul></ul>", "- a\n  - b");
    is(
        "<ul><li><input type=checkbox checked> done</li><li><input type=checkbox>not</li></ul>",
        "- [x] done\n- [ ] not",
    );
    // As Word writes them.
    is(
        "<p class=MsoListParagraph style='mso-list:l0 level1 lfo1'><![if !supportLists]><span style='mso-list:Ignore'>·<span>&nbsp;&nbsp;</span></span><![endif]>One<o:p></o:p></p><p class=MsoListParagraph style='mso-list:l0 level2 lfo1'><span style='mso-list:Ignore'>o&nbsp;</span>Two</p><p style='mso-list:l1 level1 lfo2'><span style='mso-list:Ignore'>1.&nbsp;</span>Three</p>",
        "- One\n   - Two\n1. Three",
    );
}

#[test]
fn tables_are_tables_only_with_columns() {
    is(
        "<table><thead><tr><th>a<th>b</thead><tbody><tr><td>c|d<td><p>e</p><p>f</p></table>",
        "| a | b |\n| --- | --- |\n| c\\|d | e f |",
    );
    is(
        "<table><tr><td><b>a</b></td></tr><tr><td>b</td></tr></table>",
        "**a**\nb",
    );
}

#[test]
fn only_what_is_formatted_is_worth_it() {
    for plain in [
        "",
        "one two",
        "<p>one</p><p>two</p>",
        "<span style='color:red;font-size:30px'>one</span>",
        "<b> </b>one",
        "<style>b { color: red }</style><script>'<b>a</b>'</script>one",
        // Colours from an editor of code.
        "<div style='font-family: Menlo, monospace; white-space: pre;'><div><span style='font-style: italic'>// a</span></div></div>",
    ] {
        assert_eq!(to_markdown(plain), None, "{plain}");
    }
}

#[test]
fn nothing_but_a_web_address_is_a_link() {
    is("<a href='javascript:a()'>one</a> <b>two</b>", "one **two**");
    is(
        "<a href='https://a.b/c d'>one</a> <b>two</b>",
        "one **two**",
    );
    is(
        "<a href='https://a.b/(c)'>one [two]</a>",
        "[one \\[two\\]](<https://a.b/(c)>)",
    );
    is(
        "<img src='https://a.b/c.png' alt='a cat'>",
        "![a cat](https://a.b/c.png)",
    );
    is(
        "<b>a</b><img src='data:image/png;base64,AAAA'><img src='https://t.co/p.gif'>",
        "**a**",
    );
}

#[test]
fn words_that_look_like_markdown_stay_words() {
    is(
        "<p># a</p><p>1. b</p><p>- c</p><p>5 * 3 a_b *d* <b>x</b></p>",
        "\\# a\n\n1\\. b\n\n\\- c\n\n5 * 3 a_b \\*d\\* **x**",
    );
    is(
        "<p>&lt;b&gt; &amp;copy; &amp; <b>x</b></p>",
        "\\<b> \\&copy; & **x**",
    );
}

#[test]
fn it_goes_very_deep() {
    let deep = format!("{}<b>a</b>", "<ul><li>".repeat(50_000));
    assert!(to_markdown(&deep).unwrap().ends_with('a'));
}

proptest! {
    #[test]
    fn anything_can_be_pasted(html in "(<(b|i|p|ul|ol|li|table|tr|td|pre|h1|a href='https://a.b'|/b|/i|/p|/ul|/li|/table|/pre|br|div|blockquote)>|[a-z*_#&;<>\"'é ế`|\\\\-]{0,6}){0,30}") {
        if let Some(text) = to_markdown(&html) {
            highlight(&text);
        }
    }

    /// Whatever the elements are around it, no word is lost.
    #[test]
    fn every_word_arrives(parts in prop::collection::vec(prop_oneof![
        "[A-Z]{1,4} ?",
        prop::sample::select(vec![
            "<b>", "</b>", "<i>", "</i>", "<p>", "</p>", "<ul>", "<ol>", "</ul>", "</ol>", "<li>",
            "</li>", "<table>", "<caption>", "</caption>", "<tr>", "<td>", "</td>", "</table>", "<pre>",
            "</pre>", "<h1>", "</h1>", "<blockquote>", "</blockquote>", "<a href='https://a.b'>", "</a>",
            "<code>", "</code>", "<div>", "</div>", "<br>", "<hr>", "<p style='mso-list:l0 level1'>",
        ]).prop_map(str::to_owned),
    ], 0..40)) {
        let html: String = parts.concat();
        if let Some(text) = to_markdown(&html) {
            let words = parts.iter().filter(|part| !part.starts_with('<'));
            let words: String = words.map(|part| part.trim()).collect();
            let arrived: String = text.chars().filter(char::is_ascii_uppercase).collect();
            prop_assert_eq!(arrived, words, "{}", html);
        }
    }

    #[test]
    fn a_style_is_read_back(before in "[a-z.(]{0,3} ?", words in "[a-z.,!(]{0,4}[a-z][a-z.,!)]{0,4}", after in " ?[a-z.)]{0,3}") {
        let html = format!("<p>{before}<b>{words}</b>{after}</p>");
        let text = to_markdown(&html).unwrap();
        let marks = highlight(&text);
        prop_assert_eq!(marks.pairs.len(), 1, "{}", text);
    }
}
