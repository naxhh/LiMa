/// Converts a site's HTML description to Markdown, which is how LiMa stores and
/// renders descriptions (headings, bold/italic, lists, inline links, images).
///
/// Descriptions can't embed players, but a video shouldn't disappear either: known
/// YouTube/Vimeo iframes become a normal link before the (player-less) markup is dropped.
pub fn html_to_markdown(html: &str) -> String {
    if html.trim().is_empty() {
        return String::new();
    }
    let html = replace_video_iframes(html);
    let converter = htmd::HtmlToMarkdown::builder()
        .skip_tags(vec!["script", "style", "iframe", "noscript"])
        .build();
    let md = converter
        .convert(&html)
        .unwrap_or_else(|_| html.to_string());

    // Collapse runs of blank lines (sites pad with empty paragraphs) and trailing spaces,
    // keeping Markdown's two-space hard breaks.
    let mut out = String::with_capacity(md.len());
    let mut blank = 0;
    for line in md.lines() {
        let line = if line.ends_with("  ") && !line.trim().is_empty() {
            line
        } else {
            line.trim_end()
        };
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
            out.push('\n');
            continue;
        }
        blank = 0;
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

/// Swaps YouTube/Vimeo embed iframes for a visible link. Other iframes (and any
/// fallback content they contain) are dropped as before.
fn replace_video_iframes(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find("<iframe") {
        let start = pos + rel;
        let Some(gt) = lower[start..].find('>') else {
            break;
        };
        let end = start + gt + 1;
        out.push_str(&html[pos..start]);
        if let Some(link) = iframe_video_link(&html[start..end]) {
            out.push_str(&link);
        }
        // Skip the iframe's fallback content too, not just its opening tag.
        pos = lower[end..]
            .find("</iframe")
            .and_then(|close| {
                let close = end + close;
                lower[close..].find('>').map(|gt| close + gt + 1)
            })
            .unwrap_or(end);
    }
    out.push_str(&html[pos..]);
    out
}

/// A Markdown-friendly link paragraph for a recognised video iframe.
fn iframe_video_link(tag: &str) -> Option<String> {
    let src = attr(tag, "src")?;
    let src = src.trim();
    let parsed = if let Some(rest) = src.strip_prefix("//") {
        url::Url::parse(&format!("https:{rest}")).ok()?
    } else {
        url::Url::parse(src).ok()?
    };
    let host = parsed.host_str()?.to_ascii_lowercase();
    let (watch, platform) = if host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com")
    {
        (
            format!(
                "https://www.youtube.com/watch?v={}",
                embed_id(parsed.path(), "embed")?
            ),
            "YouTube",
        )
    } else if host == "youtu.be" {
        (
            format!(
                "https://www.youtube.com/watch?v={}",
                video_id(parsed.path())?
            ),
            "YouTube",
        )
    } else if host == "player.vimeo.com" || host == "vimeo.com" || host.ends_with(".vimeo.com") {
        (
            format!("https://vimeo.com/{}", embed_id(parsed.path(), "video")?),
            "Vimeo",
        )
    } else {
        return None;
    };
    let label = attr(tag, "title")
        .map(|t| t.trim().to_string())
        .filter(|t| {
            !t.is_empty()
                && !t.eq_ignore_ascii_case("YouTube video player")
                && !t.eq_ignore_ascii_case("Vimeo video player")
        })
        .unwrap_or_else(|| format!("Watch on {platform}"));
    Some(format!(
        "<p><a href=\"{}\">{}</a></p>",
        escape_html(&watch),
        escape_html(&label)
    ))
}

/// The id after `/<kind>/` (an embed or player path), when it looks like an id.
fn embed_id(path: &str, kind: &str) -> Option<String> {
    let mut parts = path.trim_matches('/').split('/');
    if !parts.next()?.eq_ignore_ascii_case(kind) {
        return None;
    }
    video_id(parts.next()?)
}

fn video_id(id: &str) -> Option<String> {
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(id.to_string())
}

/// Reads an attribute from one `<iframe ...>` tag, ignoring `data-src` and friends.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let bytes = tag.as_bytes();
    for (i, _) in lower.match_indices(name) {
        if i > 0 && !bytes[i - 1].is_ascii_whitespace() {
            continue;
        }
        let mut j = i + name.len();
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= bytes.len() || bytes[j] != b'=' {
            continue;
        }
        j += 1;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= bytes.len() {
            return None;
        }
        let quote = bytes[j];
        if quote == b'"' || quote == b'\'' {
            let start = j + 1;
            let end = tag[start..].find(quote as char)?;
            return Some(tag[start..start + end].to_string());
        }
        let start = j;
        let end = tag[start..]
            .find(|c: char| c.is_ascii_whitespace() || c == '>')
            .map(|e| start + e)
            .unwrap_or(tag.len());
        return Some(tag[start..end].to_string());
    }
    None
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_html_to_markdown() {
        let md = html_to_markdown(
            "<h3>Update</h3><p>Hello <b>world</b> &amp; <a href=\"https://x.y\">link</a></p><p><br><br></p><p><br></p><ul><li>one</li><li>two</li></ul><script>alert(1)</script>",
        );
        assert!(md.contains("### Update"), "{md}");
        assert!(md.contains("Hello **world**"), "{md}");
        assert!(md.contains("[link](https://x.y)"), "{md}");
        assert!(
            md.lines().any(|l| l.starts_with('*') && l.ends_with("one")),
            "{md}"
        );
        assert!(!md.contains("alert"), "{md}");
        assert!(!md.contains("\n\n\n"), "{md}");
        assert_eq!(html_to_markdown("   "), "");
    }

    #[test]
    fn keeps_embedded_videos_as_links() {
        let md = html_to_markdown(
            r#"<div data-youtube-video=""><iframe class="editor-youtube" src="https://www.youtube-nocookie.com/embed/0E9z4JUyQdI?rel=1" allowfullscreen></iframe></div><p>A Portal turret powered by an ESP32-S3</p>"#,
        );
        assert!(
            md.contains("[Watch on YouTube](https://www.youtube.com/watch?v=0E9z4JUyQdI)"),
            "{md}"
        );
        assert!(md.contains("A Portal turret"), "{md}");
        assert!(!md.contains("iframe"), "{md}");

        let vimeo = html_to_markdown(
            r#"<iframe src="https://player.vimeo.com/video/123456789?h=abc" title="Turret build"></iframe>"#,
        );
        assert!(
            vimeo.contains("[Turret build](https://vimeo.com/123456789)"),
            "{vimeo}"
        );

        // Unknown players and iframes without a usable id leave nothing behind.
        assert!(
            !html_to_markdown(r#"<iframe src="https://example.com/embed/x"></iframe>"#)
                .contains("example.com")
        );
        assert_eq!(
            html_to_markdown(r#"<iframe src="https://www.youtube.com/embed/"></iframe>"#),
            ""
        );
    }
}
