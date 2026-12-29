"""Adapt the existing test-first packaging script in a disposable Intel runner only."""
from pathlib import Path
import os, platform
assert os.getenv("GITHUB_ACTIONS") == "true" and platform.machine() == "x86_64"
def change(file, old, new):
    path=Path(file)
    src=path.read_text()
    assert old in src, old
    path.write_text(src.replace(old,new))
b='macos/build.sh'
t='macos/build-translator.sh'
for f in [b,t]:
    change(f,'$(uname -m)" == arm64','$(uname -m)" == x86_64')
change('build.rs','Command::new("clang")','Command::new("clang").args(["-arch", if env::var("CARGO_CFG_TARGET_ARCH").unwrap()=="aarch64" {"arm64"} else {"x86_64"}])')
change('macos/CMakeLists.txt','add_compile_options(-mcpu=apple-m1)','if(CMAKE_OSX_ARCHITECTURES STREQUAL "arm64")\n  add_compile_options(-mcpu=apple-m1)\nendif()')
change(t,'-DCMAKE_OSX_ARCHITECTURES=arm64','-DCMAKE_OSX_ARCHITECTURES="$arch" -DCMAKE_SYSTEM_NAME=Darwin -DCMAKE_SYSTEM_PROCESSOR="$arch"')
change(t,'= arm64\nminimum','= "$arch"\nminimum')
change(t,'status=0','if [[ "$arch" == arm64 ]]; then exit 0; fi\nstatus=0')
change(b,'target=aarch64-apple-darwin','target=x86_64-apple-darwin\nexport arch=x86_64')
change(b,'cargo build --release --locked --bin SnapInk','''cargo build --release --locked --bin SnapInk
hostexe="$CARGO_TARGET_DIR/$target/release/SnapInk"
export arch=arm64
target=aarch64-apple-darwin
export CARGO_BUILD_TARGET="$target"
translator="$CARGO_TARGET_DIR/$target/release/Translator"
bash macos/build-translator.sh "$translator"
cargo build --release --locked --bin SnapInk''')
change(b,'"$exe" >"$work/launch.log"','echo "Smoke test of Intel host build. ARM executable checked statically only."\n"$hostexe" >"$work/launch.log"')
