//! What all the pages of the lab look like.

/// Their colours, in light and in dark, and their letters. It goes before the style of each page. The colours are told
/// apart also by who sees few of them. A page that lets somebody choose says it with `data-theme`, and without it the
/// page is as the system is.
pub const STYLE: &str = include_str!("page.css");
