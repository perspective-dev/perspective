// ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
// ┃ ██████ ██████ ██████       █      █      █      █      █ █▄  ▀███ █       ┃
// ┃ ▄▄▄▄▄█ █▄▄▄▄▄ ▄▄▄▄▄█  ▀▀▀▀▀█▀▀▀▀▀ █ ▀▀▀▀▀█ ████████▌▐███ ███▄  ▀█ █ ▀▀▀▀▀ ┃
// ┃ █▀▀▀▀▀ █▀▀▀▀▀ █▀██▀▀ ▄▄▄▄▄ █ ▄▄▄▄▄█ ▄▄▄▄▄█ ████████▌▐███ █████▄   █ ▄▄▄▄▄ ┃
// ┃ █      ██████ █  ▀█▄       █ ██████      █      ███▌▐███ ███████▄ █       ┃
// ┣━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┫
// ┃ Copyright (c) 2017, the Perspective Authors.                              ┃
// ┃ ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌ ┃
// ┃ This file is part of the Perspective library, distributed under the terms ┃
// ┃ of the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). ┃
// ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛

mod block;
mod entity;
mod events;
mod inline;

use events::{Align, Event, Tag};
use perspective_js::utils::global;
use web_sys::{DocumentFragment, Element, Node};

/// Render markdown as DOM nodes.
pub fn markdown_fragment(text: &str) -> DocumentFragment {
    let mut writer = Writer::default();
    for event in block::parse(text) {
        match event {
            Event::Start(tag) => writer.start(tag),
            Event::End => writer.end(),
            event => writer.leaf(event),
        }
    }

    while !writer.stack.is_empty() {
        writer.end();
    }

    let fragment = global::document().create_document_fragment();
    for node in writer.root {
        let _ = fragment.append_child(&node);
    }

    fragment
}

fn element(name: &str) -> Element {
    global::document().create_element(name).unwrap()
}

fn text_node(text: &str) -> Node {
    global::document().create_text_node(text).into()
}

fn is_allowed_url(url: &str) -> bool {
    let url = url.trim().to_ascii_lowercase();
    url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:")
}

fn heading_name(level: u8) -> &'static str {
    match level {
        1 => "h1",
        2 => "h2",
        3 => "h3",
        4 => "h4",
        5 => "h5",
        _ => "h6",
    }
}

fn align_class(align: &Align) -> Option<&'static str> {
    match align {
        Align::None => None,
        Align::Left => Some("chat-md-align-left"),
        Align::Center => Some("chat-md-align-center"),
        Align::Right => Some("chat-md-align-right"),
    }
}

fn external_link(dest_url: &str) -> Element {
    let anchor = element("a");
    let _ = anchor.set_attribute("href", dest_url);
    let _ = anchor.set_attribute("target", "_blank");
    let _ = anchor.set_attribute("rel", "noopener noreferrer");
    anchor
}

enum Frame {
    Node(Element),
    Pre(Element),
    HeadRow(Element),
    Transparent(Vec<Node>),
    Image {
        dest_url: String,
        children: Vec<Node>,
    },
}

#[derive(Default)]
struct Writer {
    stack: Vec<Frame>,
    root: Vec<Node>,
    aligns: Vec<Align>,
    in_head: bool,
    cell_idx: usize,
}

impl Writer {
    fn start(&mut self, tag: Tag) {
        let frame = match tag {
            Tag::Paragraph => Frame::Node(element("p")),
            Tag::Heading(level) => Frame::Node(element(heading_name(level))),
            Tag::BlockQuote => Frame::Node(element("blockquote")),
            Tag::CodeBlock(lang) => {
                let code = element("code");
                if let Some(lang) = lang
                    && !lang.is_empty()
                {
                    let _ = code.set_attribute("data-lang", &lang);
                }

                Frame::Pre(code)
            },
            Tag::List(None) => Frame::Node(element("ul")),
            Tag::List(Some(start)) => {
                let list = element("ol");
                if start != 1 {
                    let _ = list.set_attribute("start", &start.to_string());
                }

                Frame::Node(list)
            },
            Tag::Item => Frame::Node(element("li")),
            Tag::Emphasis => Frame::Node(element("em")),
            Tag::Strong => Frame::Node(element("strong")),
            Tag::Strikethrough => Frame::Node(element("del")),
            Tag::Link { dest_url, title } if is_allowed_url(&dest_url) => {
                let anchor = external_link(&dest_url);
                if !title.is_empty() {
                    let _ = anchor.set_attribute("title", &title);
                }

                Frame::Node(anchor)
            },
            Tag::Link { .. } => Frame::Transparent(vec![]),
            Tag::Image { dest_url } => Frame::Image {
                dest_url,
                children: vec![],
            },
            Tag::Table(aligns) => {
                self.aligns = aligns;
                Frame::Node(element("table"))
            },
            Tag::TableHead => {
                self.in_head = true;
                self.cell_idx = 0;
                Frame::HeadRow(element("tr"))
            },
            Tag::TableRow => {
                self.cell_idx = 0;
                Frame::Node(element("tr"))
            },
            Tag::TableCell => {
                let cell = element(if self.in_head { "th" } else { "td" });
                if let Some(class) = self.aligns.get(self.cell_idx).and_then(align_class) {
                    let _ = cell.set_attribute("class", class);
                }

                self.cell_idx += 1;
                Frame::Node(cell)
            },
        };

        self.stack.push(frame);
    }

    fn end(&mut self) {
        match self.stack.pop() {
            Some(Frame::Node(tag)) => self.append(tag.into()),
            Some(Frame::Pre(code)) => {
                let pre = element("pre");

                // Code blocks scroll horizontally (`viewer.css`), so they
                // opt into the viewer's scrollbar styling like every
                // other scroller in the shadow root.
                let _ = pre.set_attribute("class", "scrollable");
                let _ = pre.append_child(&code);
                self.append(pre.into());
            },
            Some(Frame::HeadRow(row)) => {
                self.in_head = false;
                let head = element("thead");
                let _ = head.append_child(&row);
                self.append(head.into());
            },
            Some(Frame::Transparent(children)) => {
                for child in children {
                    self.append(child);
                }
            },
            Some(Frame::Image { dest_url, children }) => {
                let alt = element("span");
                let _ = alt.set_attribute("class", "chat-md-image");
                for child in children {
                    let _ = alt.append_child(&child);
                }

                self.append(alt.into());
                if is_allowed_url(&dest_url) {
                    let anchor = external_link(&dest_url);
                    let _ = anchor.append_child(&text_node(" (image)"));
                    self.append(anchor.into());
                }
            },
            None => (),
        }
    }

    fn leaf(&mut self, event: Event) {
        match event {
            Event::Text(text) => self.append(text_node(&text)),
            Event::Code(text) => {
                let code = element("code");
                let _ = code.append_child(&text_node(&text));
                self.append(code.into());
            },
            Event::SoftBreak => self.append(text_node(" ")),
            Event::HardBreak => self.append(element("br").into()),
            Event::Rule => self.append(element("hr").into()),
            Event::Start(_) | Event::End => (),
        }
    }

    fn append(&mut self, node: Node) {
        match self.stack.last_mut() {
            Some(Frame::Node(tag) | Frame::Pre(tag) | Frame::HeadRow(tag)) => {
                let _ = tag.append_child(&node);
            },
            Some(Frame::Transparent(children) | Frame::Image { children, .. }) => {
                children.push(node)
            },
            None => self.root.push(node),
        }
    }
}
