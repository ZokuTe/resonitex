//! Renderer for Resonite's in-line rich text tags.
//!
//! Resonite text (messages, names, session titles) uses an HTML-like markup
//! described at <https://wiki.resonite.com/Text_formatting>. This module turns
//! it into CPUI rich text runs. Unknown/unsupported tags are ignored;
//! `noparse` keeps its contents literal.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use cpui::{Color, FontWeight, Response, Ui};

thread_local! {
    /// Parsed and prepared documents, keyed by source markup and prepared mode.
    /// Rendering is a pure read, so the same visible messages and names are
    /// parsed only once instead of once per frame.
    static RTF_CACHE: RefCell<[HashMap<String, Arc<RtfDocument>>; 6]> =
        RefCell::new(std::array::from_fn(|_| HashMap::new()));
}

fn cache_slot(mode: RtfMode, truncate: bool) -> usize {
    let base = match mode {
        RtfMode::Plain => 0,
        RtfMode::Emphasis => 2,
        RtfMode::Message => 4,
    };
    base + usize::from(truncate)
}

fn cached_document(text: &str, mode: RtfMode, truncate: bool) -> Arc<RtfDocument> {
    let slot = cache_slot(mode, truncate);
    if let Some(document) = RTF_CACHE.with(|cache| cache.borrow()[slot].get(text).cloned()) {
        return document;
    }
    let mut document = parse_rtf(text);
    match mode {
        RtfMode::Plain => {
            if truncate {
                document.text = document.text.replace('\n', " ");
            }
        }
        RtfMode::Emphasis => sanitize_emphasis(&mut document),
        RtfMode::Message => sanitize_message(&mut document),
    }
    if mode != RtfMode::Plain && truncate {
        for span in &mut document.spans {
            span.text = span.text.replace('\n', " ");
        }
        document.text = document
            .spans
            .iter()
            .map(|span| span.text.as_str())
            .collect();
    }
    let document = Arc::new(document);
    RTF_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let map = &mut cache[slot];
        if map.len() >= 2048 {
            map.clear();
        }
        map.insert(text.to_string(), document.clone());
    });
    document
}

/// How much of the markup a label should honour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RtfMode {
    Plain,
    Emphasis,
    Message,
}

#[derive(Clone, Copy, Debug)]
pub struct RtfOptions {
    /// `0xRRGGBB`, matching the theme constants.
    pub color: u32,
    pub size: f32,
    pub line_height: f32,
    pub weight: FontWeight,
    pub truncate: bool,
    pub selectable: bool,
    pub mode: RtfMode,
}

impl RtfOptions {
    pub fn new(size: f32, line_height: f32, color: u32) -> Self {
        Self {
            color,
            size,
            line_height,
            weight: FontWeight::NORMAL,
            truncate: false,
            selectable: false,
            mode: RtfMode::Plain,
        }
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }

    pub fn truncate(mut self, truncate: bool) -> Self {
        self.truncate = truncate;
        self
    }

    pub fn selectable(mut self, selectable: bool) -> Self {
        self.selectable = selectable;
        self
    }

    pub fn emphasis(mut self) -> Self {
        self.mode = RtfMode::Emphasis;
        self
    }

    pub fn message(mut self) -> Self {
        self.mode = RtfMode::Message;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RtfAlign {
    Left,
    Center,
    Right,
}

/// Renders a rich text label. Returns the widget response so callers can place
/// it inside a container or read `clicked` when needed.
pub fn rtf_label(ui: &mut Ui, text: &str, options: RtfOptions) -> Response {
    let base_color = crate::theme::rtf_color(ui, options.color);
    let document = cached_document(text, options.mode, options.truncate);
    let base = base_color;

    if options.mode == RtfMode::Plain {
        if document.text.is_empty() {
            return ui.text("").text_size(options.size).response();
        }
        let mut element = ui
            .text(document.text.as_str())
            .text_size(options.size.clamp(4.0, 96.0))
            .text_color(base_color)
            .font_weight(options.weight);
        if options.truncate {
            element = element.truncate();
        }
        if options.selectable {
            element = element.selectable();
        }
        return element.response();
    }

    if document.spans.is_empty() {
        return ui.text("").text_size(options.size).response();
    }

    let mut size = options.size;
    let mut line_height = options.line_height;
    if options.mode == RtfMode::Message {
        match document.size {
            Some(RtfSize::Percent(percent)) => {
                let scale = (percent / 100.0).clamp(0.8, 1.4);
                size *= scale;
                line_height *= scale;
            }
            Some(RtfSize::Px(px_size)) => {
                let target = px_size.clamp(10.0, 22.0);
                let scale = target / options.size.max(1.0);
                size = target;
                line_height *= scale;
            }
            None => {}
        }
    }

    let spans = &document.spans;
    let mut paragraph = ui.rich_text::<()>(|t| {
        for span in spans {
            let color = style_color(span, base);
            let mut run = t.text(span.text.as_str()).text_color(color);
            if span.style.bold {
                run = run.font_bold();
            } else {
                run = run.font_weight(options.weight);
            }
            if span.style.italic {
                run = run.italic();
            }
            if span.style.underline {
                run = run.underline();
            }
            if span.style.strike {
                run = run.line_through();
            }
            if let Some(bg) = span.style.background {
                let mut background = Color::hex((bg >> 8) & 0x00ff_ffff);
                let alpha = ((bg & 0xff) as f32 / 255.0) * f32::from(span.style.alpha) / 255.0;
                background = background.alpha(alpha);
                run = run.bg(background);
            }
            if span.style.font.is_some() {
                // CPUI rich text runs do not switch font family inside a paragraph.
            }
        }
    });
    paragraph = paragraph
        .text_size(size.clamp(4.0, 96.0))
        .line_height(line_height.clamp(6.0, 240.0));
    if options.truncate {
        paragraph = paragraph.truncate();
    }
    if options.selectable {
        paragraph = paragraph.selectable();
    }
    paragraph.response()
}

fn style_color(span: &RtfSpan, base: Color) -> Color {
    let mut color = span
        .style
        .color
        .map(|value| Color::hex((value >> 8) & 0x00ff_ffff))
        .unwrap_or(base);
    let alpha = f32::from(span.style.alpha) / 255.0;
    color = color.alpha(alpha);
    color
}

fn sanitize_emphasis(document: &mut RtfDocument) {
    for span in &mut document.spans {
        span.style.color = None;
        span.style.background = None;
        span.style.alpha = 255;
        span.style.font = None;
        span.style.size = None;
        span.style.line_height = None;
        span.style.align = None;
    }
    document.align = None;
    document.size = None;
    document.line_height = None;
}

fn sanitize_message(document: &mut RtfDocument) {
    for span in &mut document.spans {
        span.style.font = None;
        span.style.line_height = None;
        span.style.align = None;
    }
    document.align = None;
    document.line_height = None;
}

pub fn plain_text(text: &str) -> String {
    cached_document(text, RtfMode::Plain, false).text.clone()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum RtfSize {
    Percent(f32),
    Px(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Upper,
    Lower,
}

#[derive(Clone, Debug, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    color: Option<u32>,
    background: Option<u32>,
    alpha: u8,
    font: Option<String>,
    size: Option<RtfSize>,
    line_height: Option<f32>,
    align: Option<RtfAlign>,
    case: Option<Case>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            color: None,
            background: None,
            alpha: 255,
            font: None,
            size: None,
            line_height: None,
            align: None,
            case: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct RtfSpan {
    text: String,
    style: Style,
}

#[derive(Default)]
struct RtfDocument {
    text: String,
    spans: Vec<RtfSpan>,
    align: Option<RtfAlign>,
    size: Option<RtfSize>,
    line_height: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
enum Tag {
    Bold,
    Italic,
    Underline,
    Strike,
    Color(u32),
    Alpha(u8),
    Mark(u32),
    Font(String),
    Size(RtfSize),
    LineHeight(f32),
    Align(RtfAlign),
    Upper,
    Lower,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TagKind {
    Bold,
    Italic,
    Underline,
    Strike,
    Color,
    Alpha,
    Mark,
    Font,
    Size,
    LineHeight,
    Align,
    Upper,
    Lower,
    Block,
}

impl Tag {
    fn kind(&self) -> TagKind {
        match self {
            Self::Bold => TagKind::Bold,
            Self::Italic => TagKind::Italic,
            Self::Underline => TagKind::Underline,
            Self::Strike => TagKind::Strike,
            Self::Color(_) => TagKind::Color,
            Self::Alpha(_) => TagKind::Alpha,
            Self::Mark(_) => TagKind::Mark,
            Self::Font(_) => TagKind::Font,
            Self::Size(_) => TagKind::Size,
            Self::LineHeight(_) => TagKind::LineHeight,
            Self::Align(_) => TagKind::Align,
            Self::Upper => TagKind::Upper,
            Self::Lower => TagKind::Lower,
            Self::Block => TagKind::Block,
        }
    }
}

fn parse_rtf(input: &str) -> RtfDocument {
    let mut document = RtfDocument::default();
    let mut active: Vec<Tag> = Vec::new();
    let mut index = 0;

    while index < input.len() {
        let rest = &input[index..];
        if rest.starts_with('<') {
            let Some(end) = find_tag_end(rest) else {
                push_text(&mut document, &active, "<");
                index += 1;
                continue;
            };
            let raw = &rest[1..end];
            let Some((closing, name, parameter)) = parse_tag(raw) else {
                push_text(&mut document, &active, &rest[..=end]);
                index += end + 1;
                continue;
            };
            let content_start = index + end + 1;

            if !closing && name == "noparse" {
                index = handle_noparse(input, content_start, parameter, &mut document, &active);
                continue;
            }

            handle_tag(
                &mut active,
                &mut document,
                closing,
                &name,
                parameter.as_deref(),
            );
            index = content_start;
        } else {
            let next = rest.find('<').unwrap_or(rest.len());
            push_text(&mut document, &active, &rest[..next]);
            index += next;
        }
    }

    document.text = document
        .spans
        .iter()
        .map(|span| span.text.as_str())
        .collect();
    document.align = uniform(&document.spans, |style| style.align);
    document.size = uniform(&document.spans, |style| style.size);
    document.line_height = uniform(&document.spans, |style| style.line_height);
    document
}

fn handle_noparse(
    input: &str,
    content_start: usize,
    parameter: Option<String>,
    document: &mut RtfDocument,
    active: &[Tag],
) -> usize {
    let content = &input[content_start..];
    if let Some(count) = parameter
        .as_deref()
        .and_then(|value| value.parse::<usize>().ok())
    {
        let literal: String = content.chars().take(count).collect();
        let consumed = literal.len();
        push_text(document, active, &literal);
        return content_start + consumed;
    }
    let lower = content.to_ascii_lowercase();
    if let Some(position) = lower.find("</noparse>") {
        push_text(document, active, &content[..position]);
        content_start + position + "</noparse>".len()
    } else {
        push_text(document, active, content);
        input.len()
    }
}

fn handle_tag(
    active: &mut Vec<Tag>,
    document: &mut RtfDocument,
    closing: bool,
    name: &str,
    parameter: Option<&str>,
) {
    if closing && name == "closeallblock" {
        if let Some(position) = active.iter().rposition(|tag| matches!(tag, Tag::Block)) {
            active.truncate(position);
        }
        return;
    }

    let Some((kind, tag)) = tag_for(name, parameter) else {
        match name {
            "br" if !closing => push_text(document, active, "\n"),
            "closeall" if !closing => {
                let keep = active
                    .iter()
                    .rposition(|tag| matches!(tag, Tag::Block))
                    .map(|position| position + 1)
                    .unwrap_or(0);
                active.truncate(keep);
            }
            _ => {}
        }
        return;
    };

    if closing {
        if let Some(position) = active.iter().rposition(|item| item.kind() == kind) {
            active.remove(position);
        }
        return;
    }
    if let Some(tag) = tag {
        active.push(tag);
    }
}

fn tag_for(name: &str, parameter: Option<&str>) -> Option<(TagKind, Option<Tag>)> {
    let tag = match name {
        "b" => (TagKind::Bold, Some(Tag::Bold)),
        "i" => (TagKind::Italic, Some(Tag::Italic)),
        "u" => (TagKind::Underline, Some(Tag::Underline)),
        "s" => (TagKind::Strike, Some(Tag::Strike)),
        "color" => (
            TagKind::Color,
            parameter
                .and_then(|value| parse_color(value, 255))
                .map(Tag::Color),
        ),
        "alpha" => (
            TagKind::Alpha,
            parameter.and_then(parse_alpha).map(Tag::Alpha),
        ),
        "mark" => (
            TagKind::Mark,
            Some(Tag::Mark(
                parameter
                    .and_then(|value| parse_color(value, 0x40))
                    .unwrap_or(0xffff0040),
            )),
        ),
        "font" => {
            let font = parameter
                .filter(|value| value.parse::<usize>().is_err())
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            (TagKind::Font, font.map(Tag::Font))
        }
        "size" => (TagKind::Size, parameter.and_then(parse_size).map(Tag::Size)),
        "line-height" => (
            TagKind::LineHeight,
            parameter.and_then(parse_percent).map(Tag::LineHeight),
        ),
        "align" => (
            TagKind::Align,
            parameter.and_then(parse_align).map(Tag::Align),
        ),
        "allcaps" | "smallcaps" | "uppercase" => (TagKind::Upper, Some(Tag::Upper)),
        "lowercase" => (TagKind::Lower, Some(Tag::Lower)),
        "closeallblock" => (TagKind::Block, Some(Tag::Block)),
        "sub" | "sup" | "nobr" | "gradient" | "sprite" | "glyph" => {
            return None;
        }
        _ => return None,
    };
    Some(tag)
}

fn push_text(document: &mut RtfDocument, active: &[Tag], text: &str) {
    if text.is_empty() {
        return;
    }
    let style = style_for(active);
    let text = match style.case {
        Some(Case::Upper) => text.to_uppercase(),
        Some(Case::Lower) => text.to_lowercase(),
        None => text.to_string(),
    };
    if let Some(last) = document.spans.last_mut() {
        if last.style == style {
            last.text.push_str(&text);
            return;
        }
    }
    document.spans.push(RtfSpan { text, style });
}

fn style_for(active: &[Tag]) -> Style {
    let mut style = Style::default();
    for tag in active {
        match tag {
            Tag::Bold => style.bold = true,
            Tag::Italic => style.italic = true,
            Tag::Underline => style.underline = true,
            Tag::Strike => style.strike = true,
            Tag::Color(value) => style.color = Some(*value),
            Tag::Alpha(value) => style.alpha = *value,
            Tag::Mark(value) => style.background = Some(*value),
            Tag::Font(value) => style.font = Some(value.clone()),
            Tag::Size(value) => style.size = Some(*value),
            Tag::LineHeight(value) => style.line_height = Some(*value),
            Tag::Align(value) => style.align = Some(*value),
            Tag::Upper => style.case = Some(Case::Upper),
            Tag::Lower => style.case = Some(Case::Lower),
            Tag::Block => {}
        }
    }
    style
}

fn uniform<T: Copy + PartialEq>(
    spans: &[RtfSpan],
    value: impl Fn(&Style) -> Option<T>,
) -> Option<T> {
    let mut found = None;
    for span in spans.iter().filter(|span| !span.text.is_empty()) {
        let current = value(&span.style)?;
        match found {
            Some(previous) if previous != current => return None,
            None => found = Some(current),
            _ => {}
        }
    }
    found
}

fn find_tag_end(input: &str) -> Option<usize> {
    let mut quote = None;
    for (index, character) in input.char_indices().skip(1) {
        match character {
            '"' | '\'' if quote.is_none() => quote = Some(character),
            '"' | '\'' if quote == Some(character) => quote = None,
            '>' if quote.is_none() => return Some(index),
            _ => {}
        }
    }
    None
}

fn parse_tag(raw: &str) -> Option<(bool, String, Option<String>)> {
    let mut raw = raw.trim();
    let closing = raw.starts_with('/');
    if closing {
        raw = raw[1..].trim_start();
    }
    let name_end = raw
        .find(|character: char| character.is_whitespace() || character == '=')
        .unwrap_or(raw.len());
    let mut name = raw[..name_end].trim().to_ascii_lowercase();
    while name.ends_with('/') {
        name.pop();
    }
    if name.is_empty() || !name.starts_with(|character: char| character.is_ascii_alphabetic()) {
        return None;
    }
    let rest = raw[name_end..].trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest).trim_start();
    Some((closing, name, parse_parameter(rest)))
}

fn parse_parameter(rest: &str) -> Option<String> {
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    if let Some(quote) = rest
        .chars()
        .next()
        .filter(|value| *value == '"' || *value == '\'')
    {
        let inner = &rest[1..];
        let end = inner.find(quote)?;
        return Some(inner[..end].to_string());
    }
    Some(rest.trim_end_matches('/').trim().to_string())
}

fn parse_size(value: &str) -> Option<RtfSize> {
    let value = value.trim();
    if let Some(percent) = value.strip_suffix('%') {
        return percent
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite() && *value > 0.0)
            .map(RtfSize::Percent);
    }
    value
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(RtfSize::Px)
}

fn parse_percent(value: &str) -> Option<f32> {
    value
        .trim()
        .trim_end_matches('%')
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value > 0.0)
}

fn parse_align(value: &str) -> Option<RtfAlign> {
    match value.trim().to_ascii_lowercase().as_str() {
        "center" => Some(RtfAlign::Center),
        "right" => Some(RtfAlign::Right),
        "justify" | "left" => Some(RtfAlign::Left),
        _ => None,
    }
}

fn parse_alpha(value: &str) -> Option<u8> {
    let value = value.trim();
    if let Some(color) = parse_color(value, 255) {
        return Some((color & 0xff) as u8);
    }
    let hex = value.trim_start_matches('#');
    match hex.len() {
        1 => {
            let digit = u8::from_str_radix(hex, 16).ok()?;
            Some(digit * 17)
        }
        2 => u8::from_str_radix(hex, 16).ok(),
        _ => None,
    }
}

fn parse_color(value: &str, default_alpha: u8) -> Option<u32> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Some(hex) = value.strip_prefix('#').or_else(|| value.strip_prefix("0x")) {
        return parse_hex_color(hex, default_alpha);
    }
    named_color(&value.to_ascii_lowercase(), default_alpha)
}

fn parse_hex_color(hex: &str, default_alpha: u8) -> Option<u32> {
    let hex = hex.trim();
    match hex.len() {
        3 | 4 => {
            let digits = hex
                .char_indices()
                .map(|(index, character)| {
                    u8::from_str_radix(&character.to_string(), 16)
                        .ok()
                        .map(|value| (index, value * 17))
                })
                .collect::<Option<Vec<_>>>()?;
            let red = u32::from(digits.first()?.1);
            let green = u32::from(digits.get(1)?.1);
            let blue = u32::from(digits.get(2)?.1);
            let alpha = digits
                .get(3)
                .map(|(_, value)| u32::from(*value))
                .unwrap_or(u32::from(default_alpha));
            Some((red << 24) | (green << 16) | (blue << 8) | alpha)
        }
        6 | 8 => {
            let red = u32::from_str_radix(&hex[0..2], 16).ok()?;
            let green = u32::from_str_radix(&hex[2..4], 16).ok()?;
            let blue = u32::from_str_radix(&hex[4..6], 16).ok()?;
            let alpha = if hex.len() == 8 {
                u32::from_str_radix(&hex[6..8], 16).ok()?
            } else {
                u32::from(default_alpha)
            };
            Some((red << 24) | (green << 16) | (blue << 8) | alpha)
        }
        _ => None,
    }
}

fn named_color(name: &str, default_alpha: u8) -> Option<u32> {
    let (rgb, alpha) = match name {
        "clear" => (0x000000, 0x00),
        "white" => (0xffffff, 0xff),
        "gray" => (0x808080, 0xff),
        "black" => (0x000000, 0xff),
        "red" => (0xff0000, 0xff),
        "green" => (0x00ff00, 0xff),
        "blue" => (0x0000ff, 0xff),
        "yellow" => (0xffff00, 0xff),
        "cyan" => (0x00ffff, 0xff),
        "magenta" => (0xff00ff, 0xff),
        "orange" => (0xff8000, 0xff),
        "purple" => (0x8000ff, 0xff),
        "lime" => (0xbfff00, 0xff),
        "pink" => (0xff0080, 0xff),
        "brown" => (0x400000, 0xff),
        "neutrals.dark" => (0x11151d, 0xff),
        "neutrals.mid" => (0x2b2f35, 0xff),
        "neutrals.midlight" => (0x86888b, 0xff),
        "neutrals.light" => (0xe1e1e0, 0xff),
        "hero.yellow" => (0xf8f770, 0xff),
        "hero.green" => (0x59eb5c, 0xff),
        "hero.red" => (0xff7676, 0xff),
        "hero.purple" => (0xba64f2, 0xff),
        "hero.cyan" => (0x61d1fa, 0xff),
        "hero.orange" => (0xe69e50, 0xff),
        "mid.yellow" => (0xa0a14e, 0xff),
        "mid.green" => (0x3f9e44, 0xff),
        "mid.red" => (0xae5458, 0xff),
        "mid.purple" => (0x824aab, 0xff),
        "mid.cyan" => (0x458fab, 0xff),
        "mid.orange" => (0x976c3d, 0xff),
        "sub.yellow" => (0x484a2c, 0xff),
        "sub.green" => (0x24512c, 0xff),
        "sub.red" => (0x5d323a, 0xff),
        "sub.purple" => (0x492f64, 0xff),
        "sub.cyan" => (0x284c5d, 0xff),
        "sub.orange" => (0x48392a, 0xff),
        "dark.yellow" => (0x2b2e26, 0xff),
        "dark.green" => (0x192d24, 0xff),
        "dark.red" => (0x1a1318, 0xff),
        "dark.purple" => (0x241e35, 0xff),
        "dark.cyan" => (0x1a2a36, 0xff),
        "dark.orange" => (0x292423, 0xff),
        _ => return None,
    };
    let alpha = if alpha == 0 { 0 } else { default_alpha };
    Some((rgb << 8) | u32::from(alpha))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(input: &str) -> RtfDocument {
        parse_rtf(input)
    }

    fn styles(input: &str) -> Vec<(String, Style)> {
        doc(input)
            .spans
            .into_iter()
            .map(|span| (span.text, span.style))
            .collect()
    }

    #[test]
    fn plain_text_is_unchanged() {
        let parsed = doc("hello world");
        assert_eq!(parsed.text, "hello world");
        assert_eq!(parsed.spans.len(), 1);
    }

    #[test]
    fn nested_styles_apply_to_the_right_pieces() {
        let parsed = styles("a<b>b<i>c</i>d</b>e");
        assert_eq!(parsed.len(), 5);
        assert_eq!(parsed[0].0, "a");
        assert!(!parsed[0].1.bold);
        assert_eq!(parsed[1].0, "b");
        assert!(parsed[1].1.bold);
        assert!(!parsed[1].1.italic);
        assert_eq!(parsed[2].0, "c");
        assert!(parsed[2].1.bold && parsed[2].1.italic);
        assert_eq!(parsed[3].0, "d");
        assert!(parsed[3].1.bold && !parsed[3].1.italic);
        assert_eq!(parsed[4].0, "e");
        assert!(!parsed[4].1.bold && !parsed[4].1.italic);
    }

    #[test]
    fn overlapping_tags_close_by_name() {
        let parsed = styles("<b>bold<i>both</b>italic</i>");
        assert_eq!(parsed[0].0, "bold");
        assert!(parsed[0].1.bold && !parsed[0].1.italic);
        assert_eq!(parsed[1].0, "both");
        assert!(parsed[1].1.bold && parsed[1].1.italic);
        assert_eq!(parsed[2].0, "italic");
        assert!(!parsed[2].1.bold && parsed[2].1.italic);
    }

    #[test]
    fn colors_marks_and_alpha_are_parsed() {
        let parsed = styles("<color=#F00>red</color><color=hero.cyan>cyan</color>");
        assert_eq!(parsed[0].1.color, Some(0xff0000ff));
        assert_eq!(parsed[1].1.color, Some(0x61d1faff));

        let parsed = styles("<mark=#ffff00aa>marked</mark>");
        assert_eq!(parsed[0].1.background, Some(0xffff00aa));

        let parsed = styles("<alpha=#80><color=white>half</color></alpha>");
        assert_eq!(parsed[0].1.alpha, 0x80);
        assert_eq!(parsed[0].1.color, Some(0xffffffff));
    }

    #[test]
    fn noparse_keeps_markup_literal() {
        assert_eq!(doc("<noparse><b>bold</b></noparse>").text, "<b>bold</b>");
        assert_eq!(doc("<noparse=4><b>x</noparse>").text, "<b>x");
    }

    #[test]
    fn br_closeall_and_case_work() {
        assert_eq!(doc("a<br>b").text, "a\nb");
        assert_eq!(doc("<b>bold<closeall>plain</b>").text, "boldplain");
        assert_eq!(
            styles("<allcaps>Aa<lowercase>Bb</lowercase></allcaps>")[0].0,
            "AA"
        );
        assert_eq!(
            styles("<allcaps>Aa<lowercase>Bb</lowercase></allcaps>")[1].0,
            "bb"
        );
    }

    #[test]
    fn closeallblock_keeps_tags_before_the_block() {
        let parsed = styles("<b><closeallblock><i>x<closeall><u>y</closeallblock></b>");
        assert_eq!(parsed[0].0, "x");
        assert!(parsed[0].1.bold && parsed[0].1.italic);
        assert_eq!(parsed[1].0, "y");
        assert!(parsed[1].1.bold && !parsed[1].1.italic);
    }

    #[test]
    fn size_align_and_line_height_are_document_wide_when_uniform() {
        let parsed = doc("<size=150%><align=center>hello</align></size>");
        assert_eq!(parsed.size, Some(RtfSize::Percent(150.0)));
        assert_eq!(parsed.align, Some(RtfAlign::Center));
        assert_eq!(parsed.text, "hello");

        let parsed = doc("<line-height=200%>hello</line-height>");
        assert_eq!(parsed.line_height, Some(200.0));
    }

    #[test]
    fn fonts_marks_and_invalid_sizes_are_handled() {
        let parsed = styles("<font=\"Sarasa UI SC\">text</font>");
        assert_eq!(parsed[0].1.font.as_deref(), Some("Sarasa UI SC"));

        let parsed = styles("<mark>text</mark>");
        assert_eq!(parsed[0].1.background, Some(0xffff0040));

        assert_eq!(doc("<size=NaN>text</size>").size, None);
        assert_eq!(doc("<size=-10>text</size>").size, None);
    }

    #[test]
    fn malformed_and_unknown_tags_do_not_eat_plain_text() {
        assert_eq!(doc("2 < 3").text, "2 < 3");
        assert_eq!(doc("a<unknown>b").text, "ab");
        assert_eq!(doc("a <b>b").text, "a b");
    }

    #[test]
    fn plain_text_removes_markup() {
        assert_eq!(
            plain_text("<b>hello</b> <color=red>world</color>"),
            "hello world"
        );
    }
}
