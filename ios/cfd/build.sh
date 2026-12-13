#!/usr/bin/env bash
# Build Gmsh (CMake) and SU2 (Meson) as static libraries for one platform, then merge them with the
# in-process shim into libacd_cfd.a. Run on macOS with Xcode. MPI, Python, OpenMP, GUI, OpenCASCADE,
# TecIO, CGNS and METIS are all off.
#
#   ios/cfd/build.sh <macos|simulator|device> <outdir>
#
# macos is the host build used by CI to run the smoke case; simulator and device are the iOS builds.
# Versions are pinned below. Set GMSH_SRC / SU2_SRC to reuse checkouts.
set -euo pipefail
PLAT=${1:?platform macos|simulator|device}
OUT=$(cd "$(dirname "${2:?outdir}")" && pwd)/$(basename "$2")
HERE=$(cd "$(dirname "$0")" && pwd)
GMSH_TAG=${GMSH_TAG:-gmsh_4_15_2}
SU2_TAG=${SU2_TAG:-v8.6.0}
MINVER=16.0
JOBS=$(sysctl -n hw.ncpu)
mkdir -p "$OUT"
SRC=${SRC_CACHE:-$OUT/../src}; mkdir -p "$SRC"; SRC=$(cd "$SRC" && pwd)
GMSH_SRC=${GMSH_SRC:-$SRC/gmsh}; SU2_SRC=${SU2_SRC:-$SRC/SU2}

[ -d "$GMSH_SRC" ] || git clone --depth 1 --branch "$GMSH_TAG" https://github.com/live-clones/gmsh.git "$GMSH_SRC"
[ -d "$SU2_SRC" ] || git clone --depth 1 --branch "$SU2_TAG" https://github.com/su2code/SU2.git "$SU2_SRC"

case "$PLAT" in
  macos)     SDK=macosx;          TARGET="arm64-apple-macos13.0" ;;
  simulator) SDK=iphonesimulator; TARGET="arm64-apple-ios$MINVER-simulator" ;;
  device)    SDK=iphoneos;        TARGET="arm64-apple-ios$MINVER" ;;
  *) echo "bad platform"; exit 2 ;;
esac
SYSROOT=$(xcrun --sdk $SDK --show-sdk-path)
CC=$(xcrun --sdk $SDK -f clang); CXX=$(xcrun --sdk $SDK -f clang++)
FLAGS="-target $TARGET -isysroot $SYSROOT -O2 -fvisibility=hidden"

# ---- Gmsh: C++ API as a static library (GPL-2+ with exception) ----
cmake_args=(-S "$GMSH_SRC" -B "$OUT/gmsh-build" -DCMAKE_BUILD_TYPE=Release
  -DENABLE_BUILD_LIB=ON -DENABLE_BUILD_SHARED=OFF -DENABLE_BUILD_DYNAMIC=OFF
  -DENABLE_FLTK=OFF -DENABLE_OCC=OFF -DENABLE_MPI=OFF -DENABLE_OPENMP=OFF -DENABLE_ONELAB=OFF
  -DENABLE_GRAPHICS=OFF -DENABLE_PRIVATE_API=OFF -DENABLE_ZIPPER=OFF -DENABLE_PNG=OFF
  -DENABLE_JPEG=OFF -DENABLE_CGNS=OFF -DENABLE_MED=OFF -DENABLE_NETGEN=OFF -DENABLE_MMG=OFF
  -DENABLE_BLAS_LAPACK=OFF -DENABLE_EIGEN=ON -DENABLE_TOUCHBAR=OFF -DENABLE_PACKAGE_STRIP=OFF
  -DENABLE_BUILD_SHARED=OFF -DCMAKE_POLICY_VERSION_MINIMUM=3.5)
if [ "$PLAT" = macos ]; then
  cmake_args+=(-DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0)
else
  p=device; [ "$PLAT" = simulator ] && p=simulator
  # iOS forbids system(): stub it out in the three Gmsh files that call it (idempotent).
  sed -i '' -E 's/([^a-zA-Z_:>.])system\(/\1acd_no_system(/g' \
    "$GMSH_SRC/src/common/OS.cpp" "$GMSH_SRC/src/common/onelab.h" "$GMSH_SRC/src/graphics/gl2pgf.cpp"
  cmake_args+=(-DCMAKE_CXX_FLAGS="-include $HERE/no_system.h" -DCMAKE_C_FLAGS="-include $HERE/no_system.h")
  cmake_args+=(-DCMAKE_TOOLCHAIN_FILE="$HERE/ios.toolchain.cmake" -DACD_IOS_PLATFORM=$p)
fi
cmake "${cmake_args[@]}"
cmake --build "$OUT/gmsh-build" --target gmsh -j"$JOBS" || cmake --build "$OUT/gmsh-build" -j"$JOBS"
GMSH_LIB=$(find "$OUT/gmsh-build" -name 'libgmsh.a' | head -1)
GMSH_INC=$(dirname "$(find "$GMSH_SRC" "$OUT/gmsh-build" -name gmsh.h -path '*api*' -o -name gmsh.h | head -1)")

# ---- SU2: Meson, MPI off, static libs only (LGPL-2.1) ----
# SU2 8.6.0 has a header whose relative include only resolves by accident of -I order (one level short
# from its own directory); make it explicit. Harmless if already correct.
sed -i.bak 's#"\.\./\.\./\.\./Common/include/containers/C2DContainer.hpp"#"../../../../Common/include/containers/C2DContainer.hpp"#' \
  "$SU2_SRC/SU2_CFD/include/interfaces/cfd/CMixingPlaneInterface.hpp"
if [ ! -f "$SU2_SRC/su2preconfig.timestamp" ]; then
  # Fetches the bundled externals (Eigen, CLI11, CoDiPack, ...). Needs network.
  (cd "$SU2_SRC" && python3 preconfigure.py)
fi
CROSS="$OUT/su2-cross.ini"
cat > "$CROSS" <<INI
[binaries]
c = '$CC'
cpp = '$CXX'
ar = '$(xcrun -f ar)'
strip = '$(xcrun -f strip)'
[built-in options]
c_args = $(printf "'%s'," $FLAGS | sed 's/,$//; s/^/[/; s/$/]/')
cpp_args = $(printf "'%s'," $FLAGS | sed 's/,$//; s/^/[/; s/$/]/')
c_link_args = ['-target', '$TARGET', '-isysroot', '$SYSROOT']
cpp_link_args = ['-target', '$TARGET', '-isysroot', '$SYSROOT']
[host_machine]
system = 'darwin'
cpu_family = 'aarch64'
cpu = 'arm64'
endian = 'little'
[properties]
needs_exe_wrapper = true
INI
python3 -m venv "$OUT/venv" && "$OUT/venv/bin/pip" install --quiet 'meson>=1.8.2' ninja
export PATH="$OUT/venv/bin:$PATH"
meson setup "$OUT/su2-build" "$SU2_SRC" --cross-file "$CROSS" --default-library=static \
  -Dwith-mpi=disabled -Dwith-omp=false -Dcpu-arch= -Denable-tecio=false -Denable-cgns=false \
  -Denable-pywrapper=false -Dbuildtype=release
ninja -C "$OUT/su2-build" -j"$JOBS" SU2_CFD/src/libSU2core.a Common/src/libSU2Common.a
SU2_LIBS=$(find "$OUT/su2-build" -name 'libSU2*.a')
echo "SU2 libs: $SU2_LIBS"

# ---- Shim: SU2_CFD.cpp with main renamed, plus the extern "C" entry point ----
INCS=$(for d in "$SU2_SRC/Common/include" "$SU2_SRC/SU2_CFD/include" "$SU2_SRC/externals/CLI11" \
    "$SU2_SRC/externals/eigen" "$SU2_SRC/externals/codi/include" "$SU2_SRC/externals/medi/include" \
    "$SU2_SRC/externals/opdi/include" "$SU2_SRC/externals/mel/include" "$SU2_SRC/externals" ; do printf -- "-I%s " "$d"; done)
$CXX $FLAGS -std=c++17 -fPIC -Dmain=su2_cfd_main $INCS -c "$SU2_SRC/SU2_CFD/src/SU2_CFD.cpp" -o "$OUT/SU2_CFD_main.o"
$CXX $FLAGS -std=c++17 -c "$HERE/su2_embed.cpp" -o "$OUT/su2_embed.o"

# ---- Merge ----
libtool -static -o "$OUT/libacd_cfd.a" "$OUT/SU2_CFD_main.o" "$OUT/su2_embed.o" $SU2_LIBS "$GMSH_LIB"
mkdir -p "$OUT/include" && cp "$GMSH_INC"/gmsh.h* "$OUT/include/" 2>/dev/null || true
echo "== sizes ($PLAT) =="
ls -l "$GMSH_LIB" $SU2_LIBS "$OUT/libacd_cfd.a" | awk '{printf "%10.2f MB  %s\n", $5/1048576, $9}'
