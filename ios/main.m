// winit takes over UIApplicationMain inside acd_ios_main(); it never returns.
extern void acd_ios_main(void);

int main(int argc, char *argv[]) {
    acd_ios_main();
    return 0;
}
