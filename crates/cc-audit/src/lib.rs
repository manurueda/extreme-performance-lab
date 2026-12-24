//! What Claude Code has installed and configured on this computer, where each thing comes from and which one wins.
//!
//! It only reads. It starts no MCP server and no hook, opens no credential and no conversation, and what it shows has no
//! secrets: see [`clean`]. Everything begins with [`Places`], which says where to look, and [`audit`], which looks:
//!
//! ```no_run
//! let places = cc_audit::Places::of(std::path::Path::new("."), None, std::env::vars().collect())?;
//! let audit = cc_audit::audit(&places, None)?;
//! println!("{}", audit.inventory.mind.model);
//! # anyhow::Ok(())
//! ```

pub mod agents;
mod ask;
pub mod backlog;
pub mod clean;
pub mod context;
pub mod cost;
pub mod diff;
pub mod export;
pub mod glob;
mod heading;
pub mod hooks;
pub mod install;
pub mod instructions;
pub mod inventory;
pub mod known;
pub mod machine;
mod markdown;
pub mod mcp;
pub mod memory;
pub mod model;
pub mod needs;
pub mod permissions;
pub mod places;
pub mod plugins;
pub mod settings;
pub mod show;
pub mod skills;
pub mod tools;

pub use inventory::{Audit, Inventory, audit};
pub use places::Places;
