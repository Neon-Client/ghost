use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo::rerun-if-env-changed=NEON_SKIP_CDYLIB_BUILD");

    if env::var_os("NEON_SKIP_CDYLIB_BUILD").is_some() {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("neon-loader must live in crates/neon-loader")
        .to_path_buf();

    watch_workspace(&workspace_root);

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let profile_dir =
        find_profile_dir(&out_dir).expect("failed to locate Cargo profile directory from OUT_DIR");
    let target_root = workspace_root.join("target");
    let cdylib_target_dir = target_root.join("neon-cdylib");

    let profile = env::var("PROFILE").unwrap();
    let target = env::var("TARGET").unwrap();
    let host = env::var("HOST").unwrap();
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let lib_name = match target_os.as_str() {
        "windows" => "neon.dll",
        "macos" => "libneon.dylib",
        _ => "libneon.so",
    };

    let dest = profile_dir.join(lib_name);

    println!("cargo::rerun-if-changed={}", dest.display());

    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let mut cmd = Command::new(cargo);

    cmd.current_dir(&workspace_root)
        .arg("build")
        .arg("-p")
        .arg("neon")
        .env("CARGO_TARGET_DIR", &cdylib_target_dir);

    match profile.as_str() {
        "debug" => {}

        "release" => {
            cmd.arg("--release");
        }

        other => {
            cmd.arg("--profile").arg(other);
        }
    }

    let built_path = if target != host {
        cmd.arg("--target").arg(&target);
        cdylib_target_dir
            .join(&target)
            .join(&profile)
            .join(lib_name)
    } else {
        cdylib_target_dir.join(&profile).join(lib_name)
    };

    let status = cmd
        .status()
        .expect("failed to invoke cargo to build neon cdylib");

    assert!(
        status.success(),
        "building neon cdylib failed with status {status}"
    );

    if !needs_copy(&built_path, &dest) {
        return;
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).expect("failed to create output profile directory");
    }

    let tmp = dest.with_extension("tmp");

    fs::copy(&built_path, &tmp).unwrap_or_else(|err| {
        panic!(
            "failed to copy {} to {}: {err}",
            built_path.display(),
            tmp.display()
        )
    });
    fs::rename(&tmp, &dest).unwrap_or_else(|err| {
        let _ = fs::remove_file(&tmp);
        panic!(
            "failed to move {} to {}: {err}",
            tmp.display(),
            dest.display()
        )
    });
}

fn needs_copy(src: &Path, dst: &Path) -> bool {
    let (Ok(src_meta), Ok(dst_meta)) = (fs::metadata(src), fs::metadata(dst)) else {
        return true;
    };

    if src_meta.len() != dst_meta.len() {
        return true;
    }

    match (src_meta.modified(), dst_meta.modified()) {
        (Ok(src_time), Ok(dst_time)) => src_time > dst_time,
        _ => true,
    }
}

fn find_profile_dir(out_dir: &Path) -> Option<PathBuf> {
    out_dir
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "build"))
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

fn watch_workspace(workspace_root: &Path) {
    for root_file in ["Cargo.toml", "Cargo.lock"] {
        let path = workspace_root.join(root_file);

        if path.exists() {
            println!("cargo::rerun-if-changed={}", path.display());
        }
    }

    let crates_dir = workspace_root.join("crates");
    let Ok(entries) = fs::read_dir(&crates_dir) else {
        return;
    };

    for entry in entries.flatten() {
        let name = entry.file_name();

        if name == "neon-loader" || name == "neon-loader-gui" {
            continue;
        }

        watch_tree(&entry.path());
    }
}

fn watch_tree(path: &Path) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };

    if meta.is_file() {
        println!("cargo::rerun-if-changed={}", path.display());
        return;
    }

    if !meta.is_dir() {
        return;
    }

    let Ok(entries) = fs::read_dir(path) else {
        return;
    };

    for entry in entries.flatten() {
        let name = entry.file_name();

        if name == "target" || name == ".git" {
            continue;
        }

        watch_tree(&entry.path());
    }
}
