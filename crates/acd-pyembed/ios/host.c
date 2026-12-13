/* Minimal iOS-simulator link test host: proves libacd_pyembed.a + Python.xcframework link into one Mach-O image. */
#include <stdio.h>
extern char *acd_pyembed_run(const char *engine_dir, const char *request_json);
extern void acd_pyembed_free(char *p);
int main(int argc, char **argv) {
    if (argc < 3) return 1;
    char *out = acd_pyembed_run(argv[1], argv[2]);
    puts(out);
    acd_pyembed_free(out);
    return 0;
}
