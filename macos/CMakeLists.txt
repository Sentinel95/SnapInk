cmake_minimum_required(VERSION 3.20...3.31)
project(SnapInkTranslate LANGUAGES C CXX)

# Build the same llama.cpp release as setup/translator/Build.ps1. The archive
# is a build dependency only. No network client, plugins or models go in the app.
include(FetchContent)
set(source_url "https://github.com/ggml-org/llama.cpp/archive/refs/tags/b13368.zip")
if(DEFINED ENV{SNAPINK_LLAMA_SOURCE_ZIP})
    set(source_url "$ENV{SNAPINK_LLAMA_SOURCE_ZIP}")
endif()
FetchContent_Declare(llama_cpp
    URL "${source_url}"
    URL_HASH SHA256=4b7bd84e4dd0d35bd086dc6c29e165edad1b6276014d584203f71b06b52d3efb
    TLS_VERIFY ON)

# Avoid tuning for a CI runner's newer CPU. Build a self-contained executable
# for the first generation of Apple silicon, using the system Accelerate framework.
add_compile_options(-mcpu=apple-m1)
foreach(option_name IN ITEMS BUILD_SHARED_LIBS LLAMA_BUILD_COMMON LLAMA_BUILD_TOOLS
        LLAMA_BUILD_TESTS LLAMA_BUILD_EXAMPLES LLAMA_BUILD_SERVER LLAMA_BUILD_APP
        LLAMA_OPENSSL GGML_NATIVE GGML_METAL GGML_BLAS GGML_BACKEND_DL GGML_OPENMP
        GGML_LLAMAFILE GGML_CPU_KLEIDIAI GGML_RPC)
    set(${option_name} OFF CACHE BOOL "" FORCE)
endforeach()
FetchContent_MakeAvailable(llama_cpp)

add_executable(SnapInkTranslate ../setup/translator/worker.cpp)
set_target_properties(SnapInkTranslate PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED YES)
target_link_libraries(SnapInkTranslate PRIVATE llama)

install(TARGETS SnapInkTranslate RUNTIME DESTINATION . COMPONENT Translator)
install(FILES "${llama_cpp_SOURCE_DIR}/LICENSE" DESTINATION .
        RENAME LICENSE-llama.cpp.txt COMPONENT Translator)
install(FILES ../models/LICENSE-Hy-MT2.txt DESTINATION . COMPONENT Translator)
