//! The names in a file of code: where each one is defined, and everywhere that it is used.
//!
//! tree-sitter reads the file and the queries for tags that come with each grammar say what is a definition or a call,
//! with a few of ours for what they leave out (constants, fields, variants). Every other identifier is a use too, of
//! kind `use`, so nothing that has the name is missing. This is about names and not about meaning: two things that are
//! called the same are the same for it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use tree_sitter::{Language as Grammar, Node, Parser, Query, QueryCursor, StreamingIterator};

/// Part of the name of the folder with the pieces. It changes by hand whenever the same file would give another piece:
/// a new grammar, a new query, another way to write it down.
pub const VERSION: &str = "v1";

/// A file above this has text in the index and no symbols.
pub const LARGEST: usize = 2 * 1024 * 1024;

/// A name above this is data, and not a name.
const LONGEST_NAME: usize = 256;

/// The languages whose symbols we know.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, clap::ValueEnum, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
#[allow(missing_docs)]
pub enum Language {
    Rust,
    Python,
    JavaScript,
    TypeScript,
    Tsx,
    Go,
}

impl Language {
    /// All of them.
    pub const ALL: [Self; 6] = [Self::Rust, Self::Python, Self::JavaScript, Self::TypeScript, Self::Tsx, Self::Go];

    /// By the end of the name of the file.
    pub fn of(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let (stem, extension) = name.rsplit_once('.')?;
        if stem.is_empty() {
            return None;
        }
        Some(match extension {
            "rs" => Self::Rust,
            "py" | "pyi" => Self::Python,
            "js" | "mjs" | "cjs" | "jsx" => Self::JavaScript,
            "ts" | "mts" | "cts" => Self::TypeScript,
            "tsx" => Self::Tsx,
            "go" => Self::Go,
            _ => return None,
        })
    }

    /// Its name, in lower case.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Python => "python",
            Self::JavaScript => "javascript",
            Self::TypeScript => "typescript",
            Self::Tsx => "tsx",
            Self::Go => "go",
        }
    }

    fn grammar(self) -> Grammar {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Self::Go => tree_sitter_go::LANGUAGE.into(),
        }
    }

    /// The queries that come with the grammar, and after them ours. If two say something about a name, the first wins.
    fn tags(self) -> String {
        match self {
            Self::Rust => [tree_sitter_rust::TAGS_QUERY, RUST].concat(),
            Self::Python => [tree_sitter_python::TAGS_QUERY, PYTHON].concat(),
            Self::JavaScript => [tree_sitter_javascript::TAGS_QUERY, JAVASCRIPT].concat(),
            Self::TypeScript | Self::Tsx => {
                [tree_sitter_javascript::TAGS_QUERY, tree_sitter_typescript::TAGS_QUERY, TYPESCRIPT].concat()
            }
            Self::Go => [tree_sitter_go::TAGS_QUERY, GO].concat(),
        }
    }

    fn tagger(self) -> &'static Tagger {
        static ALL: [OnceLock<Tagger>; 6] = [const { OnceLock::new() }; 6];
        ALL[self as usize].get_or_init(|| {
            let query =
                Query::new(&self.grammar(), &self.tags()).expect("our queries are for this version of the grammar");
            let captures = query.capture_names().iter().map(|name| Capture::of(name)).collect();
            Tagger { query, captures }
        })
    }
}

const RUST: &str = "
(const_item name: (identifier) @name) @definition.constant
(static_item name: (identifier) @name) @definition.constant
(enum_variant name: (identifier) @name) @definition.variant
(field_declaration name: (field_identifier) @name) @definition.field
(associated_type name: (type_identifier) @name) @definition.type
(function_signature_item name: (identifier) @name) @definition.method
(call_expression function: (scoped_identifier name: (identifier) @name)) @reference.call
(call_expression function: (generic_function function: (identifier) @name)) @reference.call
(call_expression function: (generic_function function: (scoped_identifier name: (identifier) @name))) @reference.call
(call_expression function: (generic_function function: (field_expression field: (field_identifier) @name))) @reference.call
(macro_invocation macro: (scoped_identifier name: (identifier) @name)) @reference.call
(impl_item trait: (scoped_type_identifier name: (type_identifier) @name)) @reference.implementation
(impl_item trait: (generic_type type: (type_identifier) @name)) @reference.implementation
(impl_item type: (generic_type type: (type_identifier) @name) !trait) @reference.implementation
(type_identifier) @name @reference.type
";

const PYTHON: &str = "
(class_definition body: (block (expression_statement (assignment left: (identifier) @name) @definition.field)))
(class_definition superclasses: (argument_list (identifier) @name) @reference.implementation)
(type (identifier) @name) @reference.type
";

const JAVASCRIPT: &str = "
(program (lexical_declaration (variable_declarator name: (identifier) @name) @definition.constant))
(program (export_statement (lexical_declaration (variable_declarator name: (identifier) @name) @definition.constant)))
(field_definition property: (property_identifier) @name) @definition.field
(class_heritage (identifier) @name) @reference.implementation
";

const TYPESCRIPT: &str = "
(program (lexical_declaration (variable_declarator name: (identifier) @name) @definition.constant))
(program (export_statement (lexical_declaration (variable_declarator name: (identifier) @name) @definition.constant)))
(type_alias_declaration name: (type_identifier) @name) @definition.type
(enum_declaration name: (identifier) @name) @definition.enum
(enum_body name: (property_identifier) @name @definition.variant)
(enum_assignment name: (property_identifier) @name) @definition.variant
(property_signature name: (property_identifier) @name) @definition.field
(public_field_definition name: (property_identifier) @name) @definition.field
(internal_module name: (identifier) @name) @definition.module
(extends_clause value: (identifier) @name) @reference.implementation
(implements_clause (type_identifier) @name) @reference.implementation
(type_identifier) @name @reference.type
";

const GO: &str = "
(source_file (const_declaration (const_spec name: (identifier) @name) @definition.constant))
(source_file (var_declaration (var_spec name: (identifier) @name) @definition.constant))
(source_file (var_declaration (var_spec_list (var_spec name: (identifier) @name) @definition.constant)))
(type_alias name: (type_identifier) @name) @definition.type
(method_elem name: (field_identifier) @name) @definition.method
(field_declaration name: (field_identifier) @name) @definition.field
";

struct Tagger {
    query: Query,
    captures: Vec<Capture>,
}

/// What a capture of a query is for.
#[derive(Clone, Copy)]
enum Capture {
    Name,
    Definition(Kind),
    Reference(Kind),
    Nothing,
}

impl Capture {
    fn of(name: &str) -> Self {
        if name == "name" {
            return Self::Name;
        }
        let kind = |text: &str| Kind::ALL.into_iter().find(|kind| kind.name() == text);
        match name.split_once('.') {
            Some(("definition", what)) => kind(what).map_or(Self::Nothing, Self::Definition),
            Some(("reference", "class")) => Self::Reference(Kind::Call),
            Some(("reference", what)) => kind(what).map_or(Self::Nothing, Self::Reference),
            _ => Self::Nothing,
        }
    }
}

macro_rules! kinds {
    ($($name:ident $text:literal,)*) => {
        /// What a name is there for.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, clap::ValueEnum, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "lowercase")]
        #[allow(missing_docs)]
        pub enum Kind { $($name,)* }

        impl Kind {
            /// All of them, in the order of the numbers that the pieces have.
            pub const ALL: [Self; [$($text),*].len()] = [$(Self::$name),*];

            /// As it is written.
            pub fn name(self) -> &'static str {
                match self { $(Self::$name => $text,)* }
            }
        }
    };
}

kinds! {
    Function "function", Method "method", Class "class", Struct "struct", Enum "enum", Union "union",
    Interface "interface", Trait "trait", Type "type", Module "module", Macro "macro", Constant "constant",
    Field "field", Variant "variant",
    Call "call", Implementation "implementation", Use "use",
}

impl Kind {
    /// The kind by its number.
    pub fn from_number(number: u64) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }

    /// The queries call nearly everything a class. The grammar knows better.
    fn refined(self, node: &str) -> Self {
        match node {
            "struct_item" => Self::Struct,
            "enum_item" | "enum_declaration" => Self::Enum,
            "union_item" => Self::Union,
            "type_item" => Self::Type,
            "trait_item" => Self::Trait,
            _ => self,
        }
    }
}

/// One time that a name is in a file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Occurrence {
    /// The line, from 1.
    pub line: u32,
    /// The byte in the line, from 1.
    pub column: u32,
    /// The last line of what is defined. For a use, the same line.
    pub end_line: u32,
    /// Whether it is defined here.
    pub definition: bool,
    /// What it is.
    pub kind: Kind,
    /// The names that it is inside of, such as `Parser::next`. Nothing if it is inside of none.
    pub inside: String,
}

/// The names of a file, each with all its times in the order of the file.
pub type Names = std::collections::BTreeMap<String, Vec<Occurrence>>;

/// Finds every name in a file. Nothing if it is too large, or if it is no text.
pub fn names(language: Language, source: &[u8]) -> Option<Names> {
    if source.len() > LARGEST {
        return None;
    }
    let text = std::str::from_utf8(source).ok()?;
    thread_local! {
        static PARSER: RefCell<Parser> = RefCell::new(Parser::new());
    }
    let tree = PARSER.with_borrow_mut(|parser| {
        parser.set_language(&language.grammar()).ok()?;
        parser.parse(text, None)
    })?;
    let tagger = language.tagger();
    let tags = tags(tagger, tree.root_node(), source);
    let mut walk = Walk { language, text, tags, found: Names::new(), inside: Vec::new() };
    walk.all(tree.root_node());
    Some(walk.found)
}

/// What a query says about the name that begins at a byte.
#[derive(Clone, Copy)]
struct Tag {
    pattern: usize,
    definition: bool,
    kind: Kind,
    /// The node of the whole definition, and its last line.
    node: usize,
    end_line: u32,
}

fn tags(tagger: &Tagger, root: Node<'_>, source: &[u8]) -> HashMap<usize, Tag> {
    let mut tags: HashMap<usize, Tag> = HashMap::new();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&tagger.query, root, source);
    while let Some(one) = matches.next() {
        let mut name = None;
        let mut what = None;
        for capture in one.captures() {
            match tagger.captures[capture.index as usize] {
                Capture::Name => name = Some(capture.node),
                Capture::Definition(kind) => {
                    what = Some((true, kind.refined(capture.node.kind()), capture.node));
                }
                Capture::Reference(kind) => what = Some((false, kind, capture.node)),
                Capture::Nothing => {}
            }
        }
        let (Some(name), Some((definition, kind, node))) = (name, what) else { continue };
        let tag = Tag {
            pattern: one.pattern_index,
            definition,
            kind,
            node: node.id(),
            end_line: number(node.end_position().row) + 1,
        };
        let place = tags.entry(name.start_byte()).or_insert(tag);
        // A definition says more than a use, and the pattern that comes first more than the ones behind.
        if (tag.definition, std::cmp::Reverse(tag.pattern)) > (place.definition, std::cmp::Reverse(place.pattern)) {
            *place = tag;
        }
    }
    tags
}

struct Walk<'a> {
    language: Language,
    text: &'a str,
    tags: HashMap<usize, Tag>,
    found: Names,
    /// The definitions that we are inside of: the depth of each one and its name.
    inside: Vec<(usize, &'a str)>,
}

impl<'a> Walk<'a> {
    fn all(&mut self, root: Node<'_>) {
        // The nodes of the definitions, to know their names when we come to them, which is before we come to the name.
        let mut named: HashMap<usize, usize> = HashMap::new();
        for (&at, tag) in self.tags.iter().filter(|(_, tag)| tag.definition) {
            let first = named.entry(tag.node).or_insert(at);
            *first = at.min(*first);
        }
        // With a cursor and without recursion: a file can be as deep as it likes.
        let mut cursor = root.walk();
        let mut depth = 0;
        loop {
            let node = cursor.node();
            if node.child_count() == 0 {
                self.leaf(node);
            } else if let Some(name) = self.opens(node, &named) {
                self.inside.push((depth, name));
            }
            if cursor.goto_first_child() {
                depth += 1;
                continue;
            }
            loop {
                self.inside.pop_if(|(at, _)| *at == depth);
                if cursor.goto_next_sibling() {
                    break;
                }
                if !cursor.goto_parent() {
                    return;
                }
                depth -= 1;
            }
        }
    }

    /// The name that what is inside of this node is inside of.
    fn opens(&self, node: Node<'_>, named: &HashMap<usize, usize>) -> Option<&'a str> {
        if node.kind() == "impl_item" {
            return self.type_name(node.child_by_field_name("type")?);
        }
        let &at = named.get(&node.id())?;
        Some(&self.text[at..at + self.text[at..].find(|c: char| !name_goes_on(c)).unwrap_or(self.text.len() - at)])
    }

    /// The first name of a type: `Parser` for `&mut Parser<'a, T>`.
    fn type_name(&self, node: Node<'_>) -> Option<&'a str> {
        let mut cursor = node.walk();
        loop {
            let node = cursor.node();
            if matches!(node.kind(), "type_identifier" | "primitive_type") {
                return self.text.get(node.byte_range());
            }
            // Down, else to the side, else up until there is a side.
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return None;
                }
            }
        }
    }

    fn leaf(&mut self, node: Node<'_>) {
        let kind = node.kind();
        if !node.is_named() || !(kind.ends_with("identifier") || kind == "shorthand_property_identifier_pattern") {
            return;
        }
        let Some(name) = self.text.get(node.byte_range()) else { return };
        if name.is_empty() || name.len() > LONGEST_NAME || name == "_" {
            return;
        }
        let tag = self.tags.get(&node.start_byte()).copied();
        let mut inside: Vec<&str> = Vec::new();
        for (_, name) in &self.inside {
            inside.push(name);
        }
        if tag.is_some_and(|tag| tag.definition) && inside.last() == Some(&name) {
            // A definition is not inside of itself.
            inside.pop();
        }
        // Go says whose a method is in front of it, and not around it.
        let receiver = (self.language == Language::Go && tag.is_some_and(|tag| tag.definition))
            .then(|| node.parent().filter(|parent| parent.kind() == "method_declaration"))
            .flatten()
            .and_then(|method| self.type_name(method.child_by_field_name("receiver")?));
        inside.extend(receiver);
        let start = node.start_position();
        let line = number(start.row) + 1;
        let occurrence = Occurrence {
            line,
            column: number(start.column) + 1,
            end_line: tag.filter(|tag| tag.definition).map_or(line, |tag| tag.end_line),
            definition: tag.is_some_and(|tag| tag.definition),
            kind: tag.map_or(Kind::Use, |tag| tag.kind),
            inside: inside.join("::"),
        };
        self.found.entry(name.to_owned()).or_default().push(occurrence);
    }
}

fn name_goes_on(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$' | '#')
}

fn number(number: usize) -> u32 {
    // A file with symbols has at most `LARGEST` bytes, so this is never cut.
    u32::try_from(number).unwrap_or(u32::MAX - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `line:column kind inside`, with a `*` for a definition.
    fn found(language: Language, source: &str, name: &str) -> Vec<String> {
        let names = names(language, source.as_bytes()).unwrap();
        let all = names.get(name).map(Vec::as_slice).unwrap_or_default();
        all.iter()
            .map(|one| {
                let star = if one.definition { "*" } else { "" };
                format!("{}:{} {star}{} {}", one.line, one.column, one.kind.name(), one.inside).trim_end().to_owned()
            })
            .collect()
    }

    #[test]
    fn every_query_is_for_its_grammar() {
        for language in Language::ALL {
            assert!(names(language, b"").unwrap().is_empty(), "{language:?}");
        }
    }

    #[test]
    fn rust() {
        let source = "\
const LIMIT: usize = 3;
pub struct Parser<'a> { text: &'a str }
enum Token { Word, End }
impl<'a> Parser<'a> {
    fn next(&mut self) -> Token {
        let word = self.text; // next is only a word here
        log!(\"next {}\", LIMIT);
        helper::<Token>(word)
    }
}
impl Iterator for Parser<'_> { fn next(&mut self) {} }
fn helper(text: &str) { Parser { text }.next(); crate::helper(LIMIT) }
";
        let of = |name| found(Language::Rust, source, name);
        assert_eq!(of("LIMIT"), ["1:7 *constant", "7:25 use Parser::next", "12:63 use helper"]);
        assert_eq!(
            of("Parser"),
            ["2:12 *struct", "4:10 implementation Parser", "11:19 type Parser", "12:25 type helper"]
        );
        assert_eq!(of("next"), ["5:8 *method Parser", "11:35 *method Parser", "12:41 call helper"]);
        assert_eq!(of("helper"), ["8:9 call Parser::next", "12:4 *function", "12:56 call helper"]);
        assert_eq!(of("Word"), ["3:14 *variant Token"]);
        assert_eq!(of("text")[0], "2:25 *field Parser");
        assert_eq!(of("Iterator"), ["11:6 implementation Parser"]);
        assert_eq!(names(Language::Rust, source.as_bytes()).unwrap()["Parser"][0].end_line, 2);
        assert_eq!(names(Language::Rust, source.as_bytes()).unwrap()["next"][0].end_line, 9);
    }

    #[test]
    fn python() {
        let source = "\
LIMIT = 3
class Reader(Base):
    size = 4
    def read(self, count: Count):
        return self.read(LIMIT)
def main():
    Reader().read(1)
";
        let of = |name| found(Language::Python, source, name);
        assert_eq!(of("LIMIT"), ["1:1 *constant", "5:26 use Reader::read"]);
        assert_eq!(of("Reader"), ["2:7 *class", "7:5 call main"]);
        assert_eq!(of("read"), ["4:9 *function Reader", "5:21 call Reader::read", "7:14 call main"]);
        assert_eq!(of("size"), ["3:5 *field Reader"]);
        assert_eq!(of("Base"), ["2:14 implementation Reader"]);
        assert_eq!(of("Count"), ["4:27 type Reader::read"]);
    }

    #[test]
    fn typescript_and_javascript() {
        let source = "\
export const limit = 3;
export interface Shape { area(): number; name: string }
type Id = string;
enum Color { Red, Blue = 2 }
export class Square extends Base implements Shape {
  side = 1;
  area(): number { return this.side * limit; }
}
const make = (id: Id) => new Square();
";
        let of = |name| found(Language::TypeScript, source, name);
        assert_eq!(of("limit"), ["1:14 *constant", "7:39 use Square::area"]);
        assert_eq!(of("Shape"), ["2:18 *interface", "5:45 implementation Square"]);
        assert_eq!(of("area"), ["2:26 *method Shape", "7:3 *method Square"]);
        assert_eq!(of("Id"), ["3:6 *type", "9:19 type make"]);
        assert_eq!(of("Color"), ["4:6 *enum"]);
        assert_eq!(of("Red"), ["4:14 *variant Color"]);
        assert_eq!(of("Blue"), ["4:19 *variant Color"]);
        assert_eq!(of("side"), ["6:3 *field Square", "7:32 use Square::area"]);
        assert_eq!(of("Square"), ["5:14 *class", "9:30 call make"]);
        assert_eq!(of("make"), ["9:7 *function"]);

        let source = "class A extends B { x = 1; go() { go(); this.go() } }\nfunction go() {}\nconst v = () => <div className={x}/>;\n";
        let of = |name| found(Language::JavaScript, source, name);
        assert_eq!(of("go"), ["1:28 *method A", "1:35 call A::go", "1:46 call A::go", "2:10 *function"]);
        assert_eq!(of("B"), ["1:17 implementation A"]);
        assert_eq!(of("v"), ["3:7 *function"]);
        assert_eq!(found(Language::Tsx, source, "v"), ["3:7 *function"]);
    }

    #[test]
    fn go() {
        let source = "\
package store
const Limit = 3
type Store struct { size int }
type Reader interface { Read(n int) error }
func (s *Store) Read(n int) error { return s.grow(Limit) }
func Open() *Store { return &Store{size: 1} }
";
        let of = |name| found(Language::Go, source, name);
        assert_eq!(of("Limit"), ["2:7 *constant", "5:51 use Read"]);
        assert_eq!(of("Store"), ["3:6 *type", "5:10 type Read", "6:14 type Open", "6:30 type Open"]);
        assert_eq!(of("Read"), ["4:25 *method Reader", "5:17 *method Store"]);
        assert_eq!(of("grow"), ["5:46 call Read"]);
        assert_eq!(of("size"), ["3:21 *field Store", "6:36 use Open"]);
    }

    #[test]
    fn broken_code_and_strange_bytes_are_no_reason_to_stop() {
        assert!(!found(Language::Rust, "fn fine() {} fn broken( { let = ; struct", "fine").is_empty());
        assert_eq!(names(Language::Rust, b"fn a() {} \xff"), None);
        assert_eq!(names(Language::Rust, &vec![b' '; LARGEST + 1]), None);
        // Nothing here calls itself, so that a file that is very deep cannot use up the stack.
        let deep = format!("fn a() {{ {}x{} }}", "(".repeat(20_000), ")".repeat(20_000));
        assert_eq!(found(Language::Rust, &deep, "x").len(), 1);
    }

    #[test]
    fn the_language_of_a_file() {
        assert_eq!(Language::of("src/a.rs"), Some(Language::Rust));
        assert_eq!(Language::of("a/b.test.tsx"), Some(Language::Tsx));
        assert_eq!(Language::of(".py"), None);
        assert_eq!(Language::of("rs"), None);
        assert_eq!(Language::of("a.d/readme"), None);
    }
}
