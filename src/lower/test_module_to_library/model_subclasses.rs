//! `class MapPaper < Paper; end` as a test body reads it. Ingest keeps an STI subclass as a library class, so neither
//! what its `create!` answers nor the associations its model declares were known where a test is typed.

use std::sync::Arc;

use crate::App;
use crate::analyze::ClassInfo;
use crate::det::{HashMap, HashSet};
use crate::dialect::{MethodReceiver, Model, ModelBodyItem};
use crate::ident::{ClassId, Symbol};
use crate::ty::{FnTy, Ty};

/// The subclasses, at any depth, of the models with a table: each as a model of that table, and what is known of it.
pub fn model_subclasses(app: &App, registry: &HashMap<ClassId, ClassInfo>) -> Vec<(Model, ClassInfo)> {
    let mut made: Vec<(Model, ClassInfo)> = Vec::new();
    let mut taken: HashSet<ClassId> = app.models.iter().map(|m| m.name.clone()).collect();
    loop {
        let before = made.len();
        for lc in app.library_classes.iter().filter(|lc| !lc.is_module) {
            let Some(parent) = &lc.parent else { continue };
            if taken.contains(&lc.name) {
                continue;
            }
            let above = match made.iter().find(|(m, _)| m.name == *parent) {
                Some((model, info)) => Some((model, info)),
                None => app
                    .models
                    .iter()
                    .find(|m| m.name == *parent && app.schema.tables.contains_key(&m.table.0))
                    .and_then(|m| Some((m, registry.get(&m.name)?))),
            };
            let Some((model, info)) = above else { continue };
            let (mut model, mut info) = (model.clone(), info.clone());
            model.name = lc.name.clone();
            model.parent = Some(parent.clone());
            // Its parent's are found through `parent`, with the key named after the class that declares them.
            model.body.retain(|item| matches!(item, ModelBodyItem::Method { .. }));
            model.body.extend(lc.methods().map(|method| ModelBodyItem::Method {
                method: method.clone(),
                leading_comments: Vec::new(),
                leading_blank_line: false,
            }));
            let own = crate::lower::class_info_from_library_class(lc);
            for method in lc.methods() {
                let (all, own) = match method.receiver {
                    MethodReceiver::Class => (&mut info.class_methods, &own.class_methods),
                    MethodReceiver::Instance => (&mut info.instance_methods, &own.instance_methods),
                };
                // Not the parent's answer where its own has no declared one.
                match own.get(&method.name) {
                    Some(sig) => all.insert(method.name.clone(), sig.clone()),
                    None => all.remove(&method.name),
                };
            }
            for name in ["new", "create", "create!"] {
                if let Some(Ty::Fn(fn_ty)) = info.class_methods.get_mut(&Symbol::from(name)) {
                    let FnTy { ret, .. } = &mut **fn_ty;
                    *ret = Arc::new(Ty::Class { id: lc.name.clone(), args: Vec::new().into() });
                }
            }
            taken.insert(lc.name.clone());
            made.push((model, info));
        }
        if made.len() == before {
            return made;
        }
    }
}
