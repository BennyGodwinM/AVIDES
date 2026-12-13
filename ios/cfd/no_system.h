// iOS marks system() unavailable. Gmsh only uses it to launch external solvers (ONELAB) and to
// post-process PGF output; neither is wanted in-process. build.sh renames those calls to this stub.
#pragma once
static inline int acd_no_system(const char* c) { (void)c; return -1; }
