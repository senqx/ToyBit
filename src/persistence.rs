//! Minimal flat-file persistence: the whole blockchain is serialized to a
//! single JSON file inside the node's data directory. No database -- just
//! enough so a node process can be killed and restarted without losing its
//! chain state.

use crate::block::Block;
use crate::chain::Blockchain;
use std::fs;
use std::path::{Path, PathBuf};

fn chain_file_path(data_dir: &str) -> PathBuf {
    Path::new(data_dir).join("chain.json")
}

/// Save the chain's blocks to `<data_dir>/chain.json`. Creates the data
/// directory if it doesn't exist yet. Best-effort: logs on failure instead
/// of panicking, since persistence is a convenience, not a correctness
/// requirement for the in-memory chain the node is already running.
pub fn save_chain(data_dir: &str, chain: &Blockchain) {
    if let Err(e) = fs::create_dir_all(data_dir) {
        eprintln!("Persistence: failed to create data dir {}: {}", data_dir, e);
        return;
    }
    match serde_json::to_string_pretty(&chain.blocks) {
        Ok(json) => {
            let path = chain_file_path(data_dir);
            let temporary = path.with_extension("json.tmp");
            if let Err(e) = fs::write(&temporary, json) {
                eprintln!("Persistence: failed to write temporary chain file: {}", e);
                return;
            }
            if let Err(e) = fs::rename(&temporary, &path) {
                eprintln!("Persistence: failed to atomically replace chain file: {}", e);
                let _ = fs::remove_file(&temporary);
            }
        }
        Err(e) => eprintln!("Persistence: failed to serialize chain: {}", e),
    }
}

/// Strict loader used by node startup. A missing file means a fresh node;
/// an unreadable, malformed, or invalid existing file is an error and must
/// never silently trigger creation of a replacement genesis chain.
pub fn load_chain_checked(data_dir: &str) -> Result<Option<Blockchain>, String> {
    let path = chain_file_path(data_dir);
    if !path.exists() { return Ok(None); }
    let data = fs::read_to_string(&path)
        .map_err(|e| format!("cannot read existing chain file {}: {}", path.display(), e))?;
    let blocks: Vec<Block> = serde_json::from_str(&data)
        .map_err(|e| format!("existing chain file {} is not valid JSON for this version: {}", path.display(), e))?;
    Blockchain::from_blocks(blocks)
        .map(Some)
        .map_err(|e| format!("existing chain file {} failed validation: {}", path.display(), e))
}
