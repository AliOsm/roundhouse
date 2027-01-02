//! CRuby emit-and-run, Spinel RBS/syntax, and strict-target refusal tests for
//! `ActiveStorage::Service::DiskService`.

use std::path::Path;
use std::process::Command;

use roundhouse::project::BuildTarget;

use super::active_storage_disk_service_app::{ASSERTIONS, MISSING_ROOT_PROBE, app};
use super::emit_and_run;

fn check_ruby_syntax_under(dir: &Path) {
    for entry in std::fs::read_dir(dir).expect("read emitted dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            check_ruby_syntax_under(&path);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rb") {
            let output = Command::new("ruby")
                .args(["-c"])
                .arg(&path)
                .output()
                .expect("spawn ruby -c");
            assert!(
                output.status.success(),
                "ruby -c failed for {}:\n{}",
                path.display(),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn active_storage_disk_service_runs_on_cruby() {
    let run = app().run_ruby(ASSERTIONS);
    run.assert_passes();
    assert!(
        run.stdout.contains("active_storage disk service passed"),
        "{}",
        run.stdout
    );
}

#[test]
fn active_storage_disk_service_missing_root_raises_argument_error_on_cruby() {
    let run = app().run_ruby(MISSING_ROOT_PROBE);
    run.assert_passes();
    assert!(
        !run.stdout.contains("missing_kw:accepted"),
        "CRuby unexpectedly accepted DiskService.new without root:\nstdout={:?}\nstderr={:?}",
        run.stdout,
        run.stderr
    );
    assert!(
        run.stdout.contains("missing_kw:rescued=")
            && run.stdout.contains("missing keyword")
            && run.stdout.contains("root"),
        "expected missing keyword :root ArgumentError, got stdout={:?} stderr={:?}",
        run.stdout,
        run.stderr
    );
}

#[test]
fn active_storage_disk_service_emits_valid_spinel_ruby_and_rbs() {
    let (tree, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "unexpected Spinel diagnostics: {errors:?}");

    let shared_rbs = std::fs::read_to_string(tree.join("runtime/active_storage.rbs"))
        .expect("read emitted runtime/active_storage.rbs");
    roundhouse::rbs::parse_app_signatures(&shared_rbs).expect("valid shared active_storage.rbs");
    assert!(
        !shared_rbs.contains("class DiskService"),
        "shared active_storage.rbs must not define DiskService:\n{shared_rbs}"
    );

    let disk_rbs = std::fs::read_to_string(tree.join("runtime/active_storage_disk.rbs"))
        .expect("read emitted runtime/active_storage_disk.rbs");
    roundhouse::rbs::parse_app_signatures(&disk_rbs).expect("valid active_storage_disk.rbs");
    assert!(
        disk_rbs.contains("class DiskService < ActiveStorage::Service"),
        "missing DiskService in active_storage_disk.rbs:\n{disk_rbs}"
    );
    assert!(
        disk_rbs.contains("def root=: (untyped value) -> String?"),
        "root= must return String? in active_storage_disk.rbs:\n{disk_rbs}"
    );
    assert!(
        disk_rbs.contains("self.@service: ActiveStorage::Service::DiskService?"),
        "missing self.@service in active_storage_disk.rbs:\n{disk_rbs}"
    );
    assert!(
        disk_rbs.contains("def self.service: () -> ActiveStorage::Service"),
        "self.service must return ActiveStorage::Service in active_storage_disk.rbs:\n{disk_rbs}"
    );

    let probe_rbs = std::fs::read_to_string(tree.join("app/models/disk_service_probe.rbs"))
        .expect("read emitted app/models/disk_service_probe.rbs");
    roundhouse::rbs::parse_app_signatures(&probe_rbs).expect("valid disk_service_probe.rbs");
    assert!(
        probe_rbs
            .lines()
            .any(|l| l.contains("def self.blob_disk_root:") && l.ends_with("-> String")),
        "expected String return for blob_disk_root:\n{probe_rbs}"
    );
    assert!(
        probe_rbs
            .lines()
            .any(|l| l.contains("def self.assign_string_root:") && l.ends_with("-> String?")),
        "expected String? return for assign_string_root:\n{probe_rbs}"
    );
    assert!(
        probe_rbs
            .lines()
            .any(|l| l.contains("def self.assign_path_root:") && l.ends_with("-> String")),
        "expected String return for assign_path_root:\n{probe_rbs}"
    );

    check_ruby_syntax_under(&tree.join("app"));
    check_ruby_syntax_under(&tree.join("runtime"));
}

#[test]
fn active_storage_disk_service_is_refused_on_strict_targets() {
    let strict_app = || {
        emit_and_run::empty_app()
            .write("db/schema.rb", "ActiveRecord::Schema[8.1].define do\nend\n")
            .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
            .write(
                "app/models/disk_service_strict_probe.rb",
                r##"class DiskServiceStrictProbe
  def self.build
    ActiveStorage::Service::DiskService.new(root: "storage/custom")
  end

  def self.is_disk?(service)
    service.is_a?(ActiveStorage::Service::DiskService)
  end
end
"##,
            )
    };

    for target in [BuildTarget::Go, BuildTarget::Rust] {
        let (_, errors) = strict_app().emit(target);
        let refusals: Vec<_> = errors
            .iter()
            .filter(|e| {
                e.contains("ruby_family_runtime_constant not supported")
                    && e.contains("ActiveStorage::Service::DiskService")
            })
            .collect();
        assert_eq!(
            refusals.len(),
            2,
            "expected DiskService.new and is_a?(DiskService) to be refused on {target:?}, got: {errors:?}"
        );
    }

    for target in [BuildTarget::Ruby, BuildTarget::Spinel] {
        let (_, errors) = strict_app().emit(target);
        assert!(errors.is_empty(), "{target:?} unexpected errors: {errors:?}");
    }
}
