use std::{path::PathBuf, process::Command};

fn resource_compiler() -> PathBuf {
    if let Some(path) = std::env::var_os("RC") {
        return PathBuf::from(path);
    }
    for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(root) = std::env::var_os(variable) else {
            continue;
        };
        let sdk = PathBuf::from(root).join("Windows Kits/10/bin");
        let mut versions: Vec<_> = std::fs::read_dir(&sdk)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("10."))
            })
            .collect();
        versions.sort();
        for version in versions.into_iter().rev() {
            for architecture in ["x64", "x86", "arm64"] {
                let compiler = version.join(architecture).join("rc.exe");
                if compiler.is_file() {
                    return compiler;
                }
            }
        }
    }
    PathBuf::from("rc.exe")
}

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-env-changed=RC");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        let manifest = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
            .join("app.manifest");
        println!("cargo:rustc-link-arg-bin=livecard=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=livecard=/MANIFESTINPUT:{}",
            manifest.display()
        );
        let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
        let output = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let version = std::env::var("CARGO_PKG_VERSION").unwrap();
        let mut numbers: Vec<_> = version
            .split('.')
            .take(3)
            .map(|part| part.parse::<u16>().unwrap_or(0).to_string())
            .collect();
        numbers.resize(4, "0".into());
        let version_numbers = numbers.join(",");
        let icon = root
            .join("assets/app.ico")
            .to_string_lossy()
            .replace('\\', "/");
        let rc = format!(
            r#"
#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {version_numbers}
PRODUCTVERSION {version_numbers}
FILEFLAGSMASK 0x3fL
FILEOS 0x40004L
FILETYPE 0x1L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "LiveCard Desktop Companion\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "livecard\0"
      VALUE "OriginalFilename", "livecard.exe\0"
      VALUE "ProductName", "LiveCard\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
        );
        let source = output.join("livecard.rc");
        let resource = output.join("livecard.res");
        std::fs::write(&source, rc).expect("写入 Windows 图标资源");
        let status = Command::new(resource_compiler())
            .arg("/nologo")
            .arg("/fo")
            .arg(&resource)
            .arg(&source)
            .status()
            .expect("需要 Windows SDK 的 rc.exe 来编译应用图标资源");
        assert!(status.success(), "编译 Windows 图标资源失败");
        println!("cargo:rustc-link-arg-bin=livecard={}", resource.display());
    }
}
