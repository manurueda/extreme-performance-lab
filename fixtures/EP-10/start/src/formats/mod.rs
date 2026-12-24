//! All the formats, one in each module.

use crate::Format;

pub mod ascii;
pub mod asciidoc;
pub mod base64;
pub mod bencode;
pub mod blocks;
pub mod box_drawing;
pub mod csv;
pub mod dictionary;
pub mod ditto;
pub mod dokuwiki;
pub mod edn;
pub mod fixed;
pub mod html;
pub mod ini;
pub mod jira;
pub mod json_columns;
pub mod json_objects;
pub mod json_rows;
pub mod json_table;
pub mod latex;
pub mod logfmt;
pub mod markdown;
pub mod mediawiki;
pub mod ndjson;
pub mod netstring;
pub mod org;
pub mod pipe;
pub mod properties;
pub mod python;
pub mod query;
pub mod rst;
pub mod runs;
pub mod semicolon;
pub mod sexpr;
pub mod sql;
pub mod toml;
pub mod transposed;
pub mod tsv;
pub mod vertical;
pub mod xml;
pub mod yaml;

/// In the order of their names.
pub const ALL: &[Format] = &[
    ascii::FORMAT,
    asciidoc::FORMAT,
    base64::FORMAT,
    bencode::FORMAT,
    blocks::FORMAT,
    box_drawing::FORMAT,
    csv::FORMAT,
    dictionary::FORMAT,
    ditto::FORMAT,
    dokuwiki::FORMAT,
    edn::FORMAT,
    fixed::FORMAT,
    html::FORMAT,
    ini::FORMAT,
    jira::FORMAT,
    json_columns::FORMAT,
    json_objects::FORMAT,
    json_rows::FORMAT,
    json_table::FORMAT,
    latex::FORMAT,
    logfmt::FORMAT,
    markdown::FORMAT,
    mediawiki::FORMAT,
    ndjson::FORMAT,
    netstring::FORMAT,
    org::FORMAT,
    pipe::FORMAT,
    properties::FORMAT,
    python::FORMAT,
    query::FORMAT,
    rst::FORMAT,
    runs::FORMAT,
    semicolon::FORMAT,
    sexpr::FORMAT,
    sql::FORMAT,
    toml::FORMAT,
    transposed::FORMAT,
    tsv::FORMAT,
    vertical::FORMAT,
    xml::FORMAT,
    yaml::FORMAT,
];
