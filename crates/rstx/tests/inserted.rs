// SPDX-FileCopyrightText: 2026 Glyph
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where a node came from that an `include` directive brought in:
//! `Document::inserted`, `Document::inserted_text` and `Document::origin`.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rstx::{
    AttrValue, Dialect, Document, FileError, FileRequest, Node, NodeId, NodeKind, ParseOptions,
    Span,
};

struct Files<'a>(&'a [(&'a str, &'a [u8])]);

impl rstx::FileResolver for Files<'_> {
    fn read(&self, request: &FileRequest<'_>) -> Result<Vec<u8>, FileError> {
        let file = self.0.iter().find(|(path, _)| *path == request.path);
        file.map(|(_, data)| data.to_vec())
            .ok_or(FileError::NotFound)
    }
}

fn parse(main: &str, files: &[(&str, &[u8])]) -> Document {
    let mut opts = ParseOptions::default();
    opts.dialect = Dialect::SphinxSubset;
    opts.keep_warnings = true;
    opts.file_insertion_enabled = true;
    opts.raw_enabled = false;
    opts.source_name = "main.rst".into();
    opts.docinfo_xform = false;
    opts.doctitle_xform = false;
    let files = Files(files);
    let mut host = rstx::Host::default();
    host.files = Some(&files);
    rstx::parse_with(main, &opts, &host).unwrap()
}

/// A line for each block that came from a file, or whose parent did not:
/// the file's index and the text at the place told; then the lines of the
/// files that no node and no directive covers.
fn places(main: &str, files: &[(&str, &[u8])]) -> String {
    fn walk(
        doc: &Document,
        id: NodeId,
        inside: Option<(usize, Span)>,
        covered: &mut Vec<(usize, Span)>,
        out: &mut String,
    ) {
        let node = doc.get(id).unwrap();
        let at = doc.origin(id);
        covered.extend(at);
        // What stands where its parent does says nothing new.
        if at != inside
            && let Some((index, span)) = at
        {
            let text = &doc.inserted_text(index)[span.start..span.end];
            let text = text.trim_end_matches('\n');
            writeln!(out, "{index} {}: {text:?}", node.kind().name()).unwrap();
        }
        for child in doc.children(id) {
            walk(doc, child, at, covered, out);
        }
    }
    let doc = parse(main, files);
    let (mut covered, mut out) = (Vec::new(), String::new());
    walk(&doc, doc.root(), None, &mut covered, &mut out);
    covered.extend(
        doc.inserted()
            .iter()
            .filter_map(|i| Some((i.parent?, i.directive))),
    );
    for index in 0..doc.inserted().len() {
        let mut start = 0;
        for line in doc.inserted_text(index).split_inclusive('\n') {
            let end = start + line.trim_end().len();
            let read = |&(i, at): &(usize, Span)| i == index && at.start < end && start < at.end;
            if !line.trim().is_empty() && !covered.iter().any(read) {
                writeln!(out, "{index} left: {:?}", line.trim_end()).unwrap();
            }
            start += line.len();
        }
    }
    out
}

const FIGURE: &[u8] = b"zq\n\n.. figure:: i.png\n   :alt: Al\n\n   Ca *b*\n\n   Le\n";
const FIGURE_PLACES: &str = r#"0 paragraph: "zq"
0 figure: ".. figure:: i.png\n   :alt: Al\n\n   Ca *b*\n\n   Le"
0 caption: "Ca *b*"
0 #text: "Ca "
0 emphasis: "*b*"
0 paragraph: "Le"
"#;
const LINES: &[u8] = b"one\n\ntwo\n\n.. image:: i.png\n   :alt: Al\n\nend\n\nafter\n";

/// Name, document, files, places.
type Case<'a> = (&'a str, &'a str, &'a [(&'a str, &'a [u8])], &'a str);

const CASES: &[Case<'_>] = &[
    (
        "blocks that touch, and one that leaves no node",
        "top\n\n.. include:: a.rst\n\nlast\n",
        &[("a.rst", b".. image:: i.png\n.. role:: red\n\nzq\n")],
        "0 image: \".. image:: i.png\"\n0 paragraph: \"zq\"\n0 left: \".. role:: red\"\n",
    ),
    (
        "a file that leaves no node",
        ".. include:: a.rst\n",
        &[("a.rst", b".. role:: red\n")],
        "0 left: \".. role:: red\"\n",
    ),
    (
        "a message and what it quotes",
        ".. include:: a.rst\n",
        &[("a.rst", b"zq\n\n.. raw:: html\n\n   <b>\n\nzq\n")],
        "0 paragraph: \"zq\"\n0 system_message: \".. raw:: html\"\n0 literal_block: \".. raw:: html\\n\\n   <b>\"\n0 paragraph: \"zq\"\n",
    ),
    (
        "start-line and end-line",
        ".. include:: a.rst\n   :start-line: 2\n   :end-line: 7\n",
        &[("a.rst", LINES)],
        "0 paragraph: \"two\"\n0 image: \".. image:: i.png\\n   :alt: Al\"\n",
    ),
    (
        "start-after and end-before",
        ".. include:: a.rst\n   :start-after: two\n   :end-before: end\n",
        &[("a.rst", LINES)],
        "0 image: \".. image:: i.png\\n   :alt: Al\"\n",
    ),
    (
        "in a list item",
        "* item\n\n  .. include:: a.rst\n\n* next\n",
        &[("a.rst", FIGURE)],
        FIGURE_PLACES,
    ),
    (
        "in a table cell",
        "+--------------------+---+\n| .. include:: a.rst | r |\n+--------------------+---+\n",
        &[("a.rst", FIGURE)],
        FIGURE_PLACES,
    ),
    (
        "tabs",
        ".. include:: a.rst\n",
        &[("a.rst", b"a\t*b*\tc\n")],
        "0 paragraph: \"a       *b*     c\"\n0 #text: \"a       \"\n0 emphasis: \"*b*\"\n0 #text: \"     c\"\n",
    ),
    (
        "one file twice",
        ".. include:: a.rst\n\n.. include:: a.rst\n   :start-line: 2\n",
        &[("a.rst", b"one\n\n*two*\n")],
        "0 paragraph: \"one\"\n0 paragraph: \"*two*\"\n1 paragraph: \"*two*\"\n",
    ),
    (
        "a file that includes one that includes one",
        ".. include:: a.rst\n",
        &[
            ("a.rst", b"a\n\n* .. include:: b.rst\n\nz\n"),
            ("b.rst", b"b\n\n.. include:: c.rst\n\ny\n"),
            ("c.rst", b".. role:: red\n\n.. image:: i.png\n"),
        ],
        "0 paragraph: \"a\"\n0 bullet_list: \"* .. include:: b.rst\"\n0 list_item: \"* .. include:: b.rst\"\n1 paragraph: \"b\"\n2 image: \".. image:: i.png\"\n1 paragraph: \"y\"\n0 paragraph: \"z\"\n2 left: \".. role:: red\"\n",
    ),
    (
        "a literal block",
        ".. include:: a.rst\n   :literal:\n   :start-line: 2\n   :end-line: 5\n",
        &[("a.rst", LINES)],
        "0 literal_block: \"two\\n\\n.. image:: i.png\"\n",
    ),
    (
        "code",
        ".. include:: a.py\n   :code: python\n",
        &[("a.py", b"x = 1\ny\n")],
        "0 literal_block: \"x = 1\\ny\"\n",
    ),
    (
        "a ring",
        ".. include:: a.rst\n",
        &[
            ("a.rst", b"a\n\n.. include:: b.rst\n\nz\n"),
            ("b.rst", b"b\n\n.. include:: a.rst\n"),
        ],
        "0 paragraph: \"a\"\n1 paragraph: \"b\"\n1 system_message: \".. include:: a.rst\"\n1 literal_block: \".. include:: a.rst\"\n0 paragraph: \"z\"\n",
    ),
    (
        "a file that is not there",
        ".. include:: a.rst\n",
        &[("a.rst", b"a\n\n.. include:: no.rst\n\nz\n")],
        "0 paragraph: \"a\"\n0 system_message: \".. include:: no.rst\"\n0 literal_block: \".. include:: no.rst\"\n0 paragraph: \"z\"\n",
    ),
    (
        "a table in the file",
        ".. include:: a.rst\n",
        &[("a.rst", b"+----+-----+\n| zq | *r* |\n+----+-----+\n")],
        "0 table: \"+----+-----+\\n| zq | *r* |\\n+----+-----+\"\n0 paragraph: \"zq\"\n0 paragraph: \"*r*\"\n",
    ),
    (
        "a section that goes on after the file",
        ".. include:: a.rst\n\nlast\n",
        &[("a.rst", b"Ti\n==\n\nbo\n")],
        "0 section: \"Ti\\n==\"\n0 #text: \"Ti\"\n0 paragraph: \"bo\"\n",
    ),
    (
        "lines that end with CR LF",
        ".. include:: a.rst\n",
        &[("a.rst", b"a *b*\r\n\r\n.. role:: red\r\n")],
        "0 paragraph: \"a *b*\"\n0 #text: \"a \"\n0 emphasis: \"*b*\"\n0 left: \".. role:: red\"\n",
    ),
    (
        "a signature",
        ".. include:: a.rst\n   :encoding: utf-8-sig\n",
        &[("a.rst", b"\xef\xbb\xbfa *b*\n\n.. role:: red\n")],
        "0 paragraph: \"a *b*\"\n0 #text: \"a \"\n0 emphasis: \"*b*\"\n0 left: \".. role:: red\"\n",
    ),
    (
        "Latin-1",
        ".. include:: a.rst\n   :encoding: latin-1\n",
        &[("a.rst", b"\xe9 *b*\n")],
        "0 paragraph: \"\u{e9} *b*\"\n0 #text: \"\u{e9} \"\n0 emphasis: \"*b*\"\n",
    ),
    (
        "a tab width of 4",
        ".. include:: a.rst\n   :tab-width: 4\n",
        &[("a.rst", b"a\t*b*\n")],
        "0 paragraph: \"a   *b*\"\n0 #text: \"a   \"\n0 emphasis: \"*b*\"\n",
    ),
    (
        "a tab width of 0",
        ".. include:: a.rst\n   :tab-width: 0\n",
        &[("a.rst", b"a \t*b*\n")],
        "0 paragraph: \"a *b*\"\n0 #text: \"a \"\n0 emphasis: \"*b*\"\n",
    ),
    (
        "a tab width below 0",
        ".. include:: a.rst\n   :tab-width: -1\n",
        &[("a.rst", b"a \t*b*\n")],
        "0 paragraph: \"a *b*\"\n0 #text: \"a \"\n0 emphasis: \"*b*\"\n",
    ),
    (
        "a file parsed on its own",
        ".. include:: a.rst\n   :parser: rst\n",
        &[("a.rst", b"a\t*b*\n\n.. role:: red\n")],
        "0 paragraph: \"a       *b*\"\n0 #text: \"a       \"\n0 emphasis: \"*b*\"\n0 left: \".. role:: red\"\n",
    ),
    (
        "a vertical tab and a form feed",
        ".. include:: a.rst\n",
        &[("a.rst", b"a\x0b*b*\x0cc\n")],
        "0 paragraph: \"a *b* c\"\n0 #text: \"a \"\n0 emphasis: \"*b*\"\n0 #text: \" c\"\n",
    ),
    (
        "the file of a csv-table",
        ".. include:: a.rst\n",
        &[
            ("a.rst", b"zq\n\n.. csv-table::\n   :file: t.csv\n"),
            ("t.csv", b"c1,c2\n"),
        ],
        // Its cells have no place: their text is in neither file told.
        "0 paragraph: \"zq\"\n0 table: \".. csv-table::\\n   :file: t.csv\"\n0 paragraph: \"\"\n0 paragraph: \"\"\n",
    ),
];

#[test]
fn a_node_is_told_where_it_is_in_its_file() {
    let mut wrong = String::new();
    for (name, main, files, expected) in CASES {
        let told = places(main, files);
        if told != *expected {
            write!(wrong, "== {name}\n-- expected\n{expected}-- told\n{told}\n").unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// A file's nodes stand where they do when it is the document: every fixture
/// of docutils, read both ways.
#[test]
fn a_file_is_read_as_the_document_is() {
    fn nodes(
        doc: &Document,
        id: NodeId,
        at: &dyn Fn(NodeId) -> Option<Span>,
        text: &str,
        out: &mut Vec<String>,
    ) {
        for child in doc.children(id) {
            let node = doc.get(child).unwrap();
            let messages = matches!(node.attr("classes"), Some(AttrValue::List(all)) if all.iter().any(|c| c == "system-messages"));
            // What a message says names its line, and nobody wrote it.
            if node.kind() == NodeKind::SystemMessage || messages {
                continue;
            }
            // The end of a file ends its last block, blank lines or not.
            let place = at(child).map(|at| (at.start, text[at.start..at.end].trim_end()));
            // What rstx makes itself is at 0 or all of the document, where
            // nothing of it is written.
            let place = place.filter(|&at| at != (0, "") && at != (0, text.trim_end()));
            out.push(format!("{:?} {:?} {place:?}", node.kind(), node.text()));
            nodes(doc, child, at, text, out);
        }
    }
    fn fixtures(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                fixtures(&path, out);
            } else if path.extension().is_some_and(|e| e == "rst") {
                out.push(path);
            }
        }
    }
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let mut files = Vec::new();
    fixtures(&corpus, &mut files);
    files.sort();
    let (mut read, mut compared, mut wrong) = (0, 0, String::new());
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        // Lines the document's own reading tells no exact place of, files
        // that insert others, and one whose last `::` waits for a literal
        // block, which the blank lines after an inclusion are to docutils.
        let inexact = text.contains(['\t', '\u{b}', '\u{c}', '\r', '\u{feff}']);
        if inexact || text.contains("include::") || text.trim_end().ends_with("::") {
            continue;
        }
        let alone = parse(&text, &[]);
        let included = parse(".. include:: a.rst\n", &[("a.rst", text.as_bytes())]);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let own = |id| alone.get(id).map(Node::span);
        let from = |id| included.origin(id).map(|(_, span)| span);
        nodes(&alone, NodeId::ROOT, &own, &text, &mut a);
        nodes(&included, NodeId::ROOT, &from, &text, &mut b);
        read += 1;
        compared += a.len();
        if let Some(i) = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)) {
            let (a, b) = (a.get(i), b.get(i));
            let path = path.strip_prefix(&corpus).unwrap().display();
            writeln!(wrong, "{path}\n  alone    {a:?}\n  included {b:?}").unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
    assert!(
        read > 900 && compared > 9000,
        "{read} files, {compared} nodes"
    );
}

/// The directive stays the place of everything it brought in, and the
/// document's source stays its own.
#[test]
fn spans_stay_in_the_source() {
    let main = "top\n\n.. include:: a.rst\n\nlast\n";
    let doc = parse(main, &[("a.rst", FIGURE)]);
    assert_eq!(doc.source(), main);
    let mut spans: Vec<&str> = (0u32..)
        .map_while(|i| doc.get(NodeId::from_u32(i)))
        .filter(|node| node.kind() != NodeKind::Document)
        .map(Node::span)
        .map(|at| main[at.start..at.end].trim_end())
        .collect();
    spans.dedup();
    assert_eq!(spans, ["top", ".. include:: a.rst", "last"]);
    let [file] = doc.inserted() else { panic!() };
    assert_eq!((file.path.as_str(), file.parent), ("a.rst", None));
    let directive = &main[file.directive.start..file.directive.end];
    assert_eq!(directive.trim_end(), ".. include:: a.rst");
}

/// In a cell of a table others' words stand between a directive's lines.
#[test]
fn the_lines_of_a_directive() {
    let table = "\
+------------------+-------+
| .. image:: p.png | other |
|    :alt: pic     | words |
|                  | more  |
+------------------+-------+
";
    let one_line = "\
+------------------+-------+
| .. image:: p.png | other |
|                  | words |
+------------------+-------+
";
    let missing = table.replace("image:: p.png", "include:: non");
    let two = [".. image:: p.png", "   :alt: pic"];
    let cases = [
        (
            table,
            &two[..],
            ".. image:: p.png | other |\n|    :alt: pic",
        ),
        (one_line, &[], ".. image:: p.png"),
        (
            &missing,
            &[".. include:: non", "   :alt: pic"],
            ".. include:: non | other |\n|    :alt: pic",
        ),
        (
            ".. image:: p.png\n   :alt: pic\n",
            &[],
            ".. image:: p.png\n   :alt: pic",
        ),
    ];
    for (source, lines, all) in cases {
        for in_a_file in [false, true] {
            let main = if in_a_file {
                ".. include:: a.rst\n"
            } else {
                source
            };
            let doc = parse(main, &[("a.rst", source.as_bytes())]);
            let start = source.find("..").unwrap();
            let told: Vec<&str> = doc
                .directive_lines(in_a_file.then_some(0), start)
                .iter()
                .map(|line| &source[line.start..line.end])
                .collect();
            assert_eq!(told, lines, "{main}{source}");
            let place = |id: NodeId| match doc.origin(id) {
                Some((_, span)) => span,
                None => doc.get(id).unwrap().span(),
            };
            let ends: Vec<&str> = (0..u32::try_from(doc.len()).unwrap())
                .map(NodeId::from_u32)
                .filter(|&id| {
                    matches!(
                        doc.get(id).unwrap().kind(),
                        NodeKind::Image | NodeKind::LiteralBlock
                    )
                })
                .map(|id| source[place(id).start..place(id).end].trim_end())
                .collect();
            assert_eq!(ends, [all], "{main}{source}");
        }
    }
}

/// The line and the column of the file at which the inserted part begins.
#[test]
fn where_the_part_begins() {
    let file: &[u8] = "zé one\r\ntwo\n\ntab\tx mark y\nlast\n".as_bytes();
    let cases = [
        ("", (1, 1), "zé one"),
        ("   :start-line: 0\n", (1, 1), "zé one"),
        ("   :start-line: 1\n", (2, 1), "two"),
        ("   :start-line: -1\n", (5, 1), "last"),
        ("   :end-line: 2\n", (1, 1), "zé one"),
        ("   :start-after: zé\n", (1, 3), " one"),
        ("   :start-after: tab\n", (4, 4), "\tx mark y"),
        ("   :start-line: 1\n   :start-after: mark\n", (4, 11), " y"),
        (
            "   :start-line: 3\n   :end-line: 4\n   :start-after: mark\n   :end-before: y\n",
            (4, 11),
            " ",
        ),
        ("   :start-line: 9\n", (6, 1), ""),
        ("   :literal:\n   :start-line: 4\n", (5, 1), "last"),
        ("   :parser: rst\n   :start-line: 1\n", (2, 1), "two"),
    ];
    for (options, begins, first) in cases {
        let doc = parse(
            &format!(".. include:: a.rst\n{options}"),
            &[("a.rst", file)],
        );
        let [part] = doc.inserted() else {
            panic!("{options}")
        };
        let written = part.written.as_deref().unwrap_or(doc.inserted_text(0));
        assert_eq!(
            (
                (part.line, part.column),
                written.lines().next().unwrap_or_default()
            ),
            (begins, first),
            "{options}"
        );
    }
}

/// What a file held before its tabs were expanded.
#[test]
fn the_text_as_written() {
    let main = ".. include:: a.rst\n   :tab-width: 4\n\n.. include:: b.rst\n";
    let doc = parse(main, &[("a.rst", b"a\tb\x0bc\n"), ("b.rst", b"d\n")]);
    let [a, b] = doc.inserted() else { panic!() };
    assert_eq!(a.written.as_deref(), Some("a\tb\x0bc\n"));
    assert_eq!((a.tab_width, doc.inserted_text(0)), (4, "a   b c\n"));
    assert_eq!((b.written.as_deref(), doc.inserted_text(1)), (None, "d\n"));
}
