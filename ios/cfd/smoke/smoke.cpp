// Smoke test: NACA0012 2D Euler. Gmsh API builds the mesh, SU2 runs it, prints CL/CD.
// Built for macOS arm64 (runs on the CI runner) from the same static libraries and sources as iOS.
#include <gmsh.h>
#include <cmath>
#include <cstdio>
#include <vector>
extern "C" int acd_su2_run(const char* workdir, const char* cfg_name);

int main(int argc, char** argv) {
  const char* dir = argc > 1 ? argv[1] : ".";
  gmsh::initialize();
  gmsh::option::setNumber("General.Terminal", 1);
  gmsh::model::add("naca0012");
  const int N = 60;
  std::vector<int> up, lo;
  auto yt = [](double x) {
    return 0.6 * (0.2969 * std::sqrt(x) - 0.1260 * x - 0.3516 * x * x + 0.2843 * x * x * x - 0.1036 * x * x * x * x);
  };
  const double lc = 0.01, lf = 5.0;
  int tag = 1, te = tag;
  for (int i = 0; i <= N; i++) {  // TE -> LE on top
    double x = 0.5 * (1 + std::cos(M_PI * i / double(N)));
    gmsh::model::geo::addPoint(x, yt(x), 0, lc * (0.2 + x), tag);
    up.push_back(tag++);
  }
  int le = up.back();
  lo.push_back(le);
  for (int i = N - 1; i >= 1; i--) {
    double x = 0.5 * (1 + std::cos(M_PI * i / double(N)));
    gmsh::model::geo::addPoint(x, -yt(x), 0, lc * (0.2 + x), tag);
    lo.push_back(tag++);
  }
  lo.push_back(te);
  int s1 = gmsh::model::geo::addSpline(up, 1);
  int s2 = gmsh::model::geo::addSpline(lo, 2);
  int cl = gmsh::model::geo::addCurveLoop({s1, s2}, 1);
  int c = gmsh::model::geo::addPoint(0.5, 0, 0, lf, 1000);
  int f1 = gmsh::model::geo::addPoint(0.5 + 20, 0, 0, lf, 1001);
  int f2 = gmsh::model::geo::addPoint(0.5, 20, 0, lf, 1002);
  int f3 = gmsh::model::geo::addPoint(0.5 - 20, 0, 0, lf, 1003);
  int f4 = gmsh::model::geo::addPoint(0.5, -20, 0, lf, 1004);
  int a1 = gmsh::model::geo::addCircleArc(f1, c, f2, 11);
  int a2 = gmsh::model::geo::addCircleArc(f2, c, f3, 12);
  int a3 = gmsh::model::geo::addCircleArc(f3, c, f4, 13);
  int a4 = gmsh::model::geo::addCircleArc(f4, c, f1, 14);
  int fl = gmsh::model::geo::addCurveLoop({a1, a2, a3, a4}, 2);
  gmsh::model::geo::addPlaneSurface({fl, cl}, 1);
  gmsh::model::geo::synchronize();
  gmsh::model::addPhysicalGroup(1, {s1, s2}, 1, "airfoil");
  gmsh::model::addPhysicalGroup(1, {a1, a2, a3, a4}, 2, "farfield");
  gmsh::model::addPhysicalGroup(2, {1}, 3, "fluid");
  gmsh::option::setNumber("Mesh.Algorithm", 6);
  gmsh::model::mesh::generate(2);
  gmsh::option::setNumber("Mesh.Format", 42);  // SU2
  gmsh::option::setNumber("Mesh.SaveAll", 0);
  std::string mesh = std::string(dir) + "/naca0012.su2";
  gmsh::write(mesh);
  std::vector<std::size_t> nt; std::vector<double> nc, np;
  gmsh::model::mesh::getNodes(nt, nc, np);
  std::printf("SMOKE mesh nodes=%zu\n", nt.size());
  gmsh::finalize();
  int rc = acd_su2_run(dir, "naca0012_euler.cfg");
  std::printf("SMOKE su2 rc=%d\n", rc);
  return rc;
}
