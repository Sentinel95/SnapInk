use std::{env, fs, path::PathBuf, process::Command};
#[path = "src/lexicon_build.rs"]
mod lexicon_build;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    lexicon_build::generate(&out);
    let mut ico = vec![0, 0, 1, 0, 4, 0];
    let mut body = vec![];
    for side in [16usize, 32, 64, 128] {
        let mut rgba = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let mut a = 0;
                let mut ink = 0;
                for j in 0..4 {
                    for i in 0..4 {
                        let fx = (x as f32 + (i as f32 + 0.5) / 4.) * 32. / side as f32;
                        let fy = (y as f32 + (j as f32 + 0.5) / 4.) * 32. / side as f32;
                        let u = (fx - 16.).abs();
                        let v = (fy - 16.).abs();
                        if (u - 8.).max(0.).hypot((v - 8.).max(0.)) <= 8. {
                            a += 1;
                            if (u.max(v) <= 10. && u.max(v) >= 7.6 && u.min(v) >= 3.)
                                || ((fx + fy - 32.).abs() <= 2.4 && (fx - fy).abs() <= 10.)
                            {
                                ink += 1
                            }
                        }
                    }
                }
                let value = if a == 0 { 0 } else { 17 + 238 * ink / a };
                rgba.extend([value as u8, value as u8, value as u8, (a * 255 / 16) as u8]);
            }
        }
        if side == 64 {
            fs::write(out.join("icon.rgba"), &rgba).unwrap()
        }
        let offset = 70 + body.len() as u32;
        let start = body.len();
        for v in [
            40,
            side as u32,
            side as u32 * 2,
            0x00200001,
            0,
            0,
            0,
            0,
            0,
            0,
        ] {
            body.extend(v.to_le_bytes())
        }
        for row in rgba.chunks_exact(side * 4).rev() {
            body.extend(row)
        }
        body.resize(body.len() + side * side.div_ceil(32) * 4, 0);
        ico.extend([side as u8, side as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend(((body.len() - start) as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        println!("cargo:rerun-if-changed=macos/Bridge.m");
        println!("cargo:rerun-if-changed=macos/Updates.h");
        let obj = out.join("Bridge.o");
        assert!(
            Command::new("clang")
                .args([
                    "-fobjc-arc",
                    "-fblocks",
                    "-mmacosx-version-min=13.0",
                    "-O2",
                    "-c",
                    "macos/Bridge.m",
                    "-o"
                ])
                .arg(&obj)
                .status()
                .unwrap()
                .success()
        );
        println!("cargo:rustc-link-arg={}", obj.display());
        println!("cargo:rustc-link-lib=objc");
        for name in [
            "AppKit",
            "Vision",
            "Carbon",
            "CoreGraphics",
            "CoreText",
            "UniformTypeIdentifiers",
        ] {
            println!("cargo:rustc-link-lib=framework={name}");
        }
        return;
    }
    ico.extend(body);
    fs::write(out.join("icon.ico"), ico).unwrap();
    fs::write(out.join("icon.rc"), "1 ICON \"icon.ico\"\n").unwrap();
    let mut candidates = vec![PathBuf::from("rc.exe")];
    if let Some(folder) = env::var_os("ProgramFiles(x86)") {
        let bin = PathBuf::from(folder).join("Windows Kits/10/bin");
        if let Ok(dirs) = fs::read_dir(bin) {
            candidates.extend(dirs.flatten().map(|entry| entry.path().join("x64/rc.exe")));
        }
    }
    for rc in candidates {
        if Command::new(rc)
            .current_dir(&out)
            .args(["/nologo", "icon.rc"])
            .status()
            .is_ok_and(|s| s.success())
        {
            println!("cargo:rustc-link-arg={}", out.join("icon.res").display());
            return;
        }
    }
    println!("cargo:warning=Windows resource compiler unavailable, skipping Explorer icon");
}
