// In-process entry point for SU2_CFD, compiled together with SU2_CFD.cpp (main renamed to
// su2_cfd_main by -Dmain=su2_cfd_main). One call = one SU2_CFD run, as `SU2_CFD <cfg>` would be,
// with the current directory switched to `workdir` so relative mesh and output names resolve there.
// LIMITATION: SU2 reports fatal errors with exit()/abort(); that ends the whole app. The Rust side
// must validate the deck and mesh first (see docs/ios-cfd.md). Not re-entrant: serialise calls.
#include <unistd.h>
#include <cstdlib>
#include <cstring>
#include <mutex>

int su2_cfd_main(int argc, char** argv);  // C++ linkage: SU2_CFD.cpp compiled with -Dmain=su2_cfd_main

namespace {
std::mutex g_lock;
}

extern "C" int acd_su2_run(const char* workdir, const char* cfg_name) {
  std::lock_guard<std::mutex> guard(g_lock);
  if (!workdir || !cfg_name) return -1;
  if (chdir(workdir) != 0) return -2;
  char prog[] = "SU2_CFD";
  char* cfg = strdup(cfg_name);
  char* argv[] = {prog, cfg, nullptr};
  int rc = su2_cfd_main(2, argv);
  free(cfg);
  return rc;
}
