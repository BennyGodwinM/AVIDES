#!/usr/bin/env bash
# Build AVL 3.40 and XFOIL 6.99 (GPL, M. Drela / MIT) as headless Windows executables and stage
# them under <dest>/tools/avl and <dest>/tools/xfoil with licence text.
#
#   bash packaging/windows/build-avl-xfoil.sh dist/acd          # in an MSYS2 MINGW64 shell
#   TOOLCHAIN_PREFIX=x86_64-w64-mingw32- bash ...                # cross-compile from Linux
#
# Needs gfortran, gcc, make-free: the programs are compiled directly (no X11, no Makefiles).
# The plot library's X11 layer (Xwin.c) is replaced by no-op stubs: the app always runs both
# programs with graphics off (PLOP / G F on stdin), so no window is ever needed.
# Each executable is smoke-tested with the stdin sequence the app uses before it is staged.
# SKIP_SMOKE=1 skips that (cross-compiling without wine).
set -euo pipefail

DEST=${1:?usage: build-avl-xfoil.sh <dest dir, e.g. dist/acd>}
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
P=${TOOLCHAIN_PREFIX:-}
FC=${P}gfortran
CC=${P}gcc
AR=${P}ar
RANLIB=${P}ranlib
EXE=${EXE_RUNNER:-}   # e.g. "wine" when cross-compiling
STATIC=${LINK_STATIC--static}  # set LINK_STATIC= to link dynamically (native Linux test)

AVL_URL=https://web.mit.edu/drela/Public/web/avl/avl3.40b.tgz
AVL_SHA=6d62e563578b79795a84958cfe4e221a4c9847fbeb4a821d45bc049934fc6a90
XFOIL_URL=https://web.mit.edu/drela/Public/web/xfoil/xfoil6.99.tgz
XFOIL_SHA=5c0250643f52ce0e75d7338ae2504ce7907f2d49a30f921826717b8ac12ebe40

mkdir -p "$DEST/tools"
DEST=$(cd "$DEST" && pwd)
W=$(mktemp -d)
trap '[ -n "${KEEP:-}" ] || rm -rf "$W"' EXIT

fetch() {  # url sha256 outfile
  curl -fsSL --retry 3 -o "$3" "$1"
  echo "$2  $3" | sha256sum -c - >/dev/null || { echo "SHA-256 mismatch for $1" >&2; exit 1; }
}
fetch "$AVL_URL" "$AVL_SHA" "$W/avl.tgz"
fetch "$XFOIL_URL" "$XFOIL_SHA" "$W/xfoil.tgz"
mkdir "$W/a" "$W/x"
tar xzf "$W/avl.tgz" -C "$W/a"
tar xzf "$W/xfoil.tgz" -C "$W/x"
AVL=$W/a/Avl
XF=$W/x/Xfoil

# Old Fortran 77 sources: legacy mode, tolerate argument-type mismatches and common blocks.
LEGACY="-std=legacy -fallow-argument-mismatch -fcommon -w"
FF="-O2 $LEGACY"

# --- no-op replacement for the plot library's X11 layer (Xwin.c)
cat > "$W/xstub.c" <<'CEOF'
/* Headless stand-in for plotlib/Xwin.c: every window call does nothing. */
#define STUB(name) void name(void) {}
STUB(gwxopen_) STUB(gwxwinopen_) STUB(gwxclose_) STUB(gwxdestroy_) STUB(gwxclear_)
STUB(gwxstatus_) STUB(gwxflush_) STUB(gwxdisplaybuffer_) STUB(gwxdrawtobuffer_)
STUB(gwxdrawtowindow_) STUB(gwxline_) STUB(gwxlinez_) STUB(gwxresize_) STUB(gwxpoly_)
STUB(gwxsetcolor_) STUB(gwxsetbgcolor_) STUB(gwxcolorname2rgb_) STUB(gwxallocrgbcolor_)
STUB(gwxfreecolor_) STUB(gwxstring_) STUB(gwxdash_) STUB(gwxreset_) STUB(gwxpen_)
STUB(gwxcurs_) STUB(gwxcursc_) STUB(gwxrevflag_)
CEOF
$CC -O2 -c "$W/xstub.c" -o "$W/xstub.o"

# Build the plot library (Fortran part only) in double or single precision.
plotlib() {  # srcdir realflags outlib
  local d=$1 flags=$2 lib=$3 o=()
  ( cd "$d"
    for f in plt_base plt_font plt_util plt_color set_subs gw_subs ps_subs plt_old plt_3D; do
      $FC -c $FF $flags $f.f -o "$W/pl_$f.o"
    done )
  rm -f "$lib"
  $AR r "$lib" "$W"/pl_*.o "$W/xstub.o" >/dev/null
  $RANLIB "$lib"
  rm -f "$W"/pl_*.o
}

# --- AVL (single precision, as upstream; non-LAPACK matrix.f)
plotlib "$AVL/plotlib" "" "$W/libPlt_avl.a"
( cd "$AVL/eispack" && $FC -c $FF eispack.f -o "$W/eispack.o" && $AR r "$W/libeispack.a" "$W/eispack.o" >/dev/null )
AOBJS="avl aoper amode amass asetup amake ainput aoutput aoutmrf aero atrim atpforc aic cdcl airutil autil aoml aplotvl aplottp aplotmd limits pltops hidden plsubs userio plutil arrow3d getvm spline sgutil matrix"
( cd "$AVL/src"
  cp second_g77.f second.f
  objs=()
  for f in $AOBJS second; do $FC -c $FF $f.f -o "$W/avl_$f.o"; objs+=("$W/avl_$f.o"); done
  $FC -o "$W/avl.exe" "${objs[@]}" "$W/libPlt_avl.a" "$W/libeispack.a" $STATIC )

# --- XFOIL (double precision, as upstream's gfortranDP build)
plotlib "$XF/plotlib" "-fdefault-real-8" "$W/libPlt_xf.a"
XOBJS="xfoil xpanel xoper xtcam xgdes xqdes xmdes xsolve xbl xblsys xpol xplots pntops xgeom xutils modify blplot polplt aread naca spline plutil iopol gui sort dplot profil userio frplot ntcalc"
( cd "$XF/src"
  objs=()
  for f in $XOBJS; do $FC -c $FF -fdefault-real-8 $f.f -o "$W/xf_$f.o"; objs+=("$W/xf_$f.o"); done
  $FC -c $FF -fdefault-real-8 ../osrc/osmap.f -o "$W/xf_osmap.o"
  $CC -O2 -DUNDERSCORE -c ../osrc/getosfile.c -o "$W/xf_getosfile.o"
  $FC -o "$W/xfoil.exe" "${objs[@]}" "$W/xf_osmap.o" "$W/xf_getosfile.o" "$W/libPlt_xf.a" $STATIC )

# --- smoke tests: the same headless stdin the app sends (crates/acd-tools avl.rs / xfoil.rs)
if [ -z "${SKIP_SMOKE:-}" ]; then
  T=$W/smoke; mkdir "$T"
  cat > "$T/t.avl" <<'AEOF'
smoke
0.0
0 0 0.0
9.0 0.9 10.0
0.25 0.0 0.0
0.0
SURFACE
Wing
14 1.0 24 -1.5
YDUPLICATE
0.0
SECTION
0.0 0.0 0.0 1.0 0.0
NACA
2412
SECTION
0.1 5.0 0.0 0.8 0.0
NACA
2412
AEOF
  ( cd "$T"
    printf 'PLOP\nG F\n\nLOAD t.avl\nOPER\nA C 0.5\nX\nST\nstab.txt\n\nQUIT\n' | $EXE "$W/avl.exe" > avl.log 2>&1 || true
    grep -q "Xnp" stab.txt || { echo "AVL smoke test failed"; tail -20 avl.log; exit 1; }
    printf 'PLOP\nG F\n\nNACA 2412\nPANE\nOPER\nVISC 500000\nITER 100\nPACC\npolar.txt\n\nASEQ 0 4 2\nPACC\n\nQUIT\n' | $EXE "$W/xfoil.exe" > xf.log 2>&1 || true
    grep -q -- "-----" polar.txt || { echo "XFOIL smoke test failed"; tail -20 xf.log; exit 1; }
    echo "smoke tests passed: $(grep -m1 'Xnp' stab.txt | tr -s ' '); $(grep -c '^ *[-0-9]' polar.txt) polar rows" )
else
  echo "SKIP_SMOKE set: executables were not run"
fi

# --- stage
mkdir -p "$DEST/tools/avl" "$DEST/tools/xfoil"
cp "$W/avl.exe" "$DEST/tools/avl/avl.exe"
cp "$W/xfoil.exe" "$DEST/tools/xfoil/xfoil.exe"
cp "$AVL/src/gpl.txt" "$DEST/tools/avl/gpl.txt"
cp "$AVL/plotlib/GPL-library" "$DEST/tools/avl/plotlib-LGPL.txt"
# The XFOIL tarball has no licence file of its own; its sources state GPL v2 or later: ship the same text.
cp "$AVL/src/gpl.txt" "$DEST/tools/xfoil/gpl.txt"
cp "$XF/plotlib/GPL-library" "$DEST/tools/xfoil/plotlib-LGPL.txt"
cp "$HERE/THIRD-PARTY-AVL-XFOIL.txt" "$DEST/tools/THIRD-PARTY-AVL-XFOIL.txt"
printf '\nSHA-256 of the source archives used:\n  avl3.40b.tgz   %s\n  xfoil6.99.tgz  %s\n' "$AVL_SHA" "$XFOIL_SHA" >> "$DEST/tools/THIRD-PARTY-AVL-XFOIL.txt"
echo "staged avl and xfoil in $DEST/tools"
