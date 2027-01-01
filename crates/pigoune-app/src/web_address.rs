use gtk::glib;

const LONGEST_ADDRESS: usize = 2000;
const WEB_SCHEMES: [&str; 2] = ["http", "https"];
const ENTITIES: [(&str, &str); 4] = [
    ("&quot;", "\""),
    ("&#39;", "'"),
    ("&#x27;", "'"),
    ("&amp;", "&"),
];

pub fn of_the_image_in(html: &[u8]) -> Option<String> {
    let html = std::str::from_utf8(html).ok()?;
    let tag = first_image_tag(html)?;
    shareable(&without_entities(attribute(tag, "src")?))
}

fn shareable(address: &str) -> Option<String> {
    let parsed = glib::Uri::parse(address.trim(), glib::UriFlags::ENCODED).ok()?;
    let scheme = parsed.scheme().to_lowercase();
    let host = parsed.host().filter(|host| !host.is_empty())?;
    if !WEB_SCHEMES.contains(&scheme.as_str()) {
        return None;
    }
    let public = glib::Uri::build(
        glib::UriFlags::ENCODED,
        &scheme,
        None,
        Some(&host.to_lowercase()),
        parsed.port(),
        &parsed.path(),
        None,
        None,
    );
    Some(public.to_str().to_string()).filter(|address| address.len() <= LONGEST_ADDRESS)
}

fn first_image_tag(html: &str) -> Option<&str> {
    let start = html
        .char_indices()
        .map(|(index, _)| index)
        .find(|index| is_an_image_tag(&html[*index..]))?;
    let tag = &html[start..];
    let mut quote = None;
    for (index, character) in tag.char_indices() {
        match (quote, character) {
            (None, '>') => return Some(&tag[..index]),
            (None, '"' | '\'') => quote = Some(character),
            (Some(open), _) if open == character => quote = None,
            _ => {}
        }
    }
    None
}

fn is_an_image_tag(html: &str) -> bool {
    let bytes = html.as_bytes();
    bytes.len() > 4
        && bytes[..4].eq_ignore_ascii_case(b"<img")
        && (bytes[4].is_ascii_whitespace() || bytes[4] == b'/')
}

fn attribute<'a>(tag: &'a str, wanted: &str) -> Option<&'a str> {
    let mut rest = tag.get(4..)?;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .find(|c: char| c.is_ascii_whitespace() || c == '=' || c == '/')
            .unwrap_or(rest.len());
        let (name, after) = rest.split_at(end.max(1).min(rest.len()));
        let after = after.trim_start();
        let Some(value) = after.strip_prefix('=') else {
            rest = after;
            continue;
        };
        let value = value.trim_start();
        let (value, after) = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => value[1..].split_once(quote)?,
            _ => value
                .find(|c: char| c.is_ascii_whitespace())
                .map_or((value, ""), |end| value.split_at(end)),
        };
        if name.eq_ignore_ascii_case(wanted) {
            return Some(value);
        }
        rest = after;
    }
}

fn without_entities(text: &str) -> String {
    ENTITIES
        .iter()
        .fold(text.to_owned(), |text, (entity, character)| {
            text.replace(entity, character)
        })
}

#[cfg(test)]
mod tests {
    use super::of_the_image_in;

    fn found(html: &str) -> Option<String> {
        of_the_image_in(html.as_bytes())
    }

    #[test]
    fn firefox_and_chrome_name_the_image_even_inside_a_link() {
        let firefox = r#"<meta http-equiv="content-type" content="text/html; charset=utf-8"><a href="https://example.org/page"><img src="https://example.org/files/photo.jpg" alt="a > b"></a>"#;
        assert_eq!(
            found(firefox).as_deref(),
            Some("https://example.org/files/photo.jpg")
        );
        let chrome = r#"<img alt="src=no" src='HTTPS://Example.org:8080/photo.jpg'/>"#;
        assert_eq!(
            found(chrome).as_deref(),
            Some("https://example.org:8080/photo.jpg")
        );
    }

    #[test]
    fn what_may_be_private_is_left_out() {
        assert_eq!(
            found(
                r#"<IMG src="https://me:secret@example.org/a%20b/caf&amp;e.png?token=1&amp;s=2#top">"#
            )
            .as_deref(),
            Some("https://example.org/a%20b/caf&e.png")
        );
    }

    #[test]
    fn only_web_addresses_are_kept() {
        for html in [
            r#"<img src="data:image/png;base64,AAAA">"#,
            r#"<img src="blob:https://example.org/1234">"#,
            r#"<img src="file:///srv/pictures/photo.png">"#,
            r#"<img src="/photo.png">"#,
            r#"<img src="https:///photo.png">"#,
            r#"<img alt="nothing">"#,
            "<img",
            "<img =",
            r#"<img src="https://example.org"#,
            r#"<image src="https://example.org/a.png">"#,
            "plain text",
            "",
        ] {
            assert_eq!(found(html), None, "{html}");
        }
        assert_eq!(of_the_image_in(&[0xFF, 0xFE, 0x3C, 0x00]), None);
        let long = format!(
            r#"<img src="https://example.org/{}.png">"#,
            "a".repeat(3000)
        );
        assert_eq!(found(&long), None);
    }
}
