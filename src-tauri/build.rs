use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

fn app_directories(project_root: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let mut apps = BTreeMap::<String, Vec<PathBuf>>::new();
    for root in [
        project_root.join("legacy").join("componentapps"),
        project_root.join("componentapps"),
    ] {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if !file_type.is_dir() || name.starts_with('.') || name.starts_with("PASTE ") {
                continue;
            }
            apps.entry(name).or_default().push(entry.path());
        }
    }
    apps
}

fn generate_componentapp_backends(project_root: &Path, output_dir: &Path) {
    let mut modules = String::new();
    let mut dispatch_arms = String::new();
    let mut backend_names = Vec::new();
    for (index, (name, directories)) in app_directories(project_root).into_iter().enumerate() {
        let backend = directories
            .iter()
            .rev()
            .map(|directory| directory.join("backend.rs"))
            .find(|path| path.is_file());
        let Some(backend) = backend else {
            continue;
        };
        println!("cargo:rerun-if-changed={}", backend.display());
        let module = format!("componentapp_backend_{index}");
        let escaped_path = backend.to_string_lossy();
        backend_names.push(format!("_app_id == {name:?}"));
        modules.push_str(&format!("#[path = {escaped_path:?}]\nmod {module};\n"));
        dispatch_arms.push_str(&format!("{name:?} => {module}::invoke(method, payload),\n"));
    }

    let source = format!(
        "{modules}\n\
         pub fn has_backend(_app_id: &str) -> bool {{ {backend_names} }}\n\
         #[allow(unused_variables)]\n\
         pub fn dispatch(app_id: &str, method: &str, payload: serde_json::Value) \
         -> Result<serde_json::Value, String> {{\n\
           match app_id {{\n\
             {dispatch_arms}\
             _ => Err(format!(\"No Rust backend is registered for componentapp {{app_id}}\")),\n\
           }}\n\
         }}\n",
        backend_names = if backend_names.is_empty() {
            "false".to_string()
        } else {
            backend_names.join(" || ")
        }
    );
    fs::write(output_dir.join("componentapp_backends.rs"), source)
        .expect("could not write componentapp backend registry");
}

fn generate_componentextension_backends(project_root: &Path, output_dir: &Path) {
    let root = project_root.join("componentextensions");
    let mut modules = String::new();
    let mut dispatch_arms = String::new();
    let mut backend_names = Vec::new();
    let entries = match fs::read_dir(&root) {
        Ok(entries) => Some(entries),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => panic!("could not list {}: {error}", root.display()),
    };
    for (index, entry) in entries.into_iter().flatten().flatten().enumerate() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if !file_type.is_dir() || name.starts_with('.') || name.starts_with("PASTE ") {
            continue;
        }
        let backend = entry.path().join("backend.rs");
        if !backend.is_file() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", backend.display());
        let module = format!("componentextension_backend_{index}");
        modules.push_str(&format!(
            "#[path = {:?}]\nmod {module};\n",
            backend.to_string_lossy()
        ));
        backend_names.push(format!("_extension_id == {name:?}"));
        dispatch_arms.push_str(&format!("{name:?} => {module}::invoke(method, payload),\n"));
    }

    let source = format!(
        "{modules}\n\
         pub fn has_backend(_extension_id: &str) -> bool {{ {backend_names} }}\n\
         #[allow(unused_variables)]\n\
         pub fn dispatch(extension_id: &str, method: &str, payload: serde_json::Value) \
         -> Result<serde_json::Value, String> {{\n\
           match extension_id {{\n\
             {dispatch_arms}\
             _ => Err(format!(\"No Rust backend is registered for componentextension {{extension_id}}\")),\n\
           }}\n\
         }}\n",
        backend_names = if backend_names.is_empty() {
            "false".to_string()
        } else {
            backend_names.join(" || ")
        }
    );
    fs::write(output_dir.join("componentextension_backends.rs"), source)
        .expect("could not write componentextension backend registry");
}

fn generate_embedded_runtime(manifest_dir: &Path, output_dir: &Path) {
    let target_dir = manifest_dir.join("target");
    let bundle_path = target_dir.join("runtime-bundle.zip");
    let hash_path = target_dir.join("runtime-bundle.sha256");
    println!("cargo:rerun-if-changed={}", bundle_path.display());
    println!("cargo:rerun-if-changed={}", hash_path.display());

    let source = if env::var("PROFILE").unwrap_or_default() == "release" {
        let bundle_hash = fs::read_to_string(&hash_path)
            .expect("runtime bundle hash is missing; run `npm run build`");
        let bundle_hash = bundle_hash.trim();
        if bundle_hash.len() != 64 || !bundle_hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            panic!("runtime bundle hash is invalid; run `npm run build`");
        }
        if !bundle_path.is_file() {
            panic!("runtime bundle is missing; run `npm run build`");
        }
        format!(
            "pub const HASH: &str = {bundle_hash:?};\n\
             pub static BUNDLE: &[u8] = include_bytes!({bundle_path:?});\n",
            bundle_path = bundle_path.to_string_lossy()
        )
    } else {
        "pub const HASH: &str = \"development\";\n\
         pub static BUNDLE: &[u8] = &[];\n"
            .to_string()
    };
    fs::write(output_dir.join("embedded_runtime.rs"), source)
        .expect("could not write embedded runtime module");
}

fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=app.manifest");
        tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(
            tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest")),
        ))
        .expect("failed to run tauri-build");
    }
    #[cfg(not(target_os = "windows"))]
    tauri_build::build();
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let project_root = manifest_dir
        .parent()
        .expect("src-tauri has no project root");
    println!(
        "cargo:rerun-if-changed={}",
        project_root.join("componentapps").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        project_root.join("legacy").join("componentapps").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        project_root.join("componentextensions").display()
    );
    let output_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    generate_componentapp_backends(project_root, &output_dir);
    generate_componentextension_backends(project_root, &output_dir);
    generate_embedded_runtime(&manifest_dir, &output_dir);
}
