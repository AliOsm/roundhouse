//! Native Spinel lane for `emit_and_run::active_storage_disk_service`.

use super::active_storage_disk_service_app::{ASSERTIONS, MISSING_ROOT_PROBE, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn active_storage_disk_service_runs_natively_on_spinel() {
    let run = app().run_spinel_with_db(ASSERTIONS);
    run.assert_passes();
    assert!(
        run.stdout.contains("active_storage disk service passed"),
        "{}",
        run.stdout
    );
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn active_storage_disk_service_missing_root_on_spinel() {
    let run = app()
        .built_apart("probes Spinel behavior on DiskService.new with missing required keyword root:")
        .run_spinel(MISSING_ROOT_PROBE);
    assert!(
        run.errors.is_empty(),
        "analysis/emission errors:\n{}",
        run.errors.join("\n")
    );
    assert!(
        !run.stdout.contains("missing_kw:accepted") && !run.stderr.contains("missing_kw:accepted"),
        "Spinel silently accepted DiskService.new without root:\nstdout={}\nstderr={}",
        run.stdout,
        run.stderr
    );
    if run.program_succeeded() {
        assert!(
            run.stdout.contains("missing_kw:rescued="),
            "Spinel ran DiskService.new without root: and neither rescued ArgumentError nor rejected at compile time:\nstdout={}\nstderr={}",
            run.stdout,
            run.stderr
        );
    } else {
        // Must be a Spinel build-stage rejection (no `contract` binary linked),
        // not a runtime crash of the compiled binary.
        assert!(
            !run.emitted.join("contract").exists(),
            "Spinel compiled `contract` binary but crashed at runtime instead of rescuing ArgumentError:\nstdout={}\nstderr={}",
            run.stdout,
            run.stderr
        );
        let compile_stdout =
            std::fs::read_to_string(run.emitted.join("compile.stdout")).unwrap_or_default();
        let compile_stderr =
            std::fs::read_to_string(run.emitted.join("compile.stderr")).unwrap_or_default();
        let combined = format!("{compile_stdout}\n{compile_stderr}");
        assert!(
            combined.contains("root")
                || combined.contains("keyword")
                || combined.contains("argument")
                || combined.contains("Argument"),
            "Spinel failed to compile DiskService.new without a missing-keyword/root diagnostic:\n{combined}"
        );
    }
}
