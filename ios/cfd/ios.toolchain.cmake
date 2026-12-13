# CMake toolchain for iOS arm64 (device or simulator), used for Gmsh.
# Usage: cmake -DCMAKE_TOOLCHAIN_FILE=ios/cfd/ios.toolchain.cmake -DACD_IOS_PLATFORM=device|simulator ...
# Needs Xcode command line tools on a macOS host. No code signing: only static libraries are built.
set(CMAKE_SYSTEM_NAME iOS)
set(CMAKE_OSX_ARCHITECTURES arm64)
set(CMAKE_OSX_DEPLOYMENT_TARGET 16.0 CACHE STRING "")
if(NOT DEFINED ACD_IOS_PLATFORM)
  set(ACD_IOS_PLATFORM device)
endif()
if(ACD_IOS_PLATFORM STREQUAL "simulator")
  set(CMAKE_OSX_SYSROOT iphonesimulator)
else()
  set(CMAKE_OSX_SYSROOT iphoneos)
endif()
# Static libraries only: configure-time try_compile must not link or sign an app.
set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)
set(CMAKE_C_FLAGS_INIT "-fvisibility=hidden")
set(CMAKE_CXX_FLAGS_INIT "-fvisibility=hidden -fvisibility-inlines-hidden")
# Cannot run target binaries at configure time.
set(CMAKE_CROSSCOMPILING TRUE)
# Gmsh also builds its command-line executable; on iOS make it a plain tool target, not an app bundle.
set(CMAKE_MACOSX_BUNDLE OFF)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
