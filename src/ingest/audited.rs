//! `audited` and `has_associated_audits` (audited 5.8), written as the model code they stand for: the associations over the
//! gem's `audits`, and the callbacks that write a row of what changed.
//!
//! The gem's `Audited::Audit` joins the tree as a model file of the app's ([`model_file`]), so a class the app derives from it
//! (`audit_class = "ShopAudit"`) is read as any model is. Who and where from is `runtime/gems/audited/audited.rb`.
//!
//! # Boundary
//!
//! * The gem is in `Gemfile.lock`, and `db/schema.rb` has its `audits`, whose `audited_changes` is json or jsonb: a text
//!   column holds YAML, which is not written.
//! * Options: `only:`, `except:`, `on:`, `associated_with:`, `redacted:`, `redaction_value:` and `update_with_comment_only:`,
//!   with literal values. Another is refused, as are `after_audit` and `around_audit`, a model that `encrypts`, and a setting
//!   of `Audited.config` other than `audit_class`, `ignored_attributes` and `current_user_method`.
//! * Not generated, so a call stays reported: `revision`, `revisions`, `revision_at`, `undo` and `combine_audits`.

use std::path::{Path, PathBuf};

use super::{IngestError, IngestResult, is_ident, survey};
use crate::App;
use crate::dialect::{Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;
use crate::schema::ColumnType;

const GEM: &str = "audited";
const AUDIT: &str = include_str!("audited/audit.rb");
const EVENTS: [&str; 4] = ["create", "update", "touch", "destroy"];

/// The gem's model, for an app that has its table and no file of that name.
pub(super) fn model_file<V: crate::vfs::Vfs + ?Sized>(vfs: &V, dir: &Path, lock: Option<&crate::gems::Lockfile>) -> Option<(PathBuf, Vec<u8>)> {
    let path = dir.join("app/models/audited/audit.rb");
    let schema = vfs.read_to_string(&dir.join("db/schema.rb")).ok()?;
    (lock?.has(GEM) && schema.contains("create_table \"audits\"") && !vfs.exists(&path)).then(|| (path, AUDIT.as_bytes().to_vec()))
}

pub(super) struct Settings {
    class: String,
    ignored: Vec<String>,
    pub user_method: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            class: "Audited::Audit".to_string(),
            ignored: ["lock_version", "created_at", "updated_at", "created_on", "updated_on"].map(str::to_string).to_vec(),
            user_method: "current_user".to_string(),
        }
    }
}

struct Auditing {
    only: Vec<String>,
    except: Vec<String>,
    on: Vec<String>,
    associated: Option<String>,
    redacted: Vec<String>,
    redaction: Expr,
    comment_alone: bool,
}
