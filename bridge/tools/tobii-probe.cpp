// SPDX-License-Identifier: GPL-3.0-only
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <winver.h>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <vector>

#ifdef _MSC_VER
#pragma comment(lib, "User32.lib")
#pragma comment(lib, "Version.lib")
#endif

// ABI verified against the shipped 7.3.0.14 DLL and the ETS2 1.62.4.2 caller.
using GetApi = void* (*)(const char*, unsigned, unsigned, void*, void*, unsigned, bool);
using VoidCall = void (*)();
using BoolCall = bool (*)();
using TrackWindow = void (*)(HWND);
using TrackTracker = void (*)(const char*);

struct HeadPose {
    float positionAndRotation[6];
    unsigned long long timestamp;
};
static_assert(sizeof(HeadPose) == 32);
using GetLatestHeadPose = bool (*)(HeadPose*);

static bool supported_version(const wchar_t* path) {
    DWORD unused = 0;
    const DWORD size = GetFileVersionInfoSizeW(path, &unused);
    if (!size) return false;
    std::vector<unsigned char> data(size);
    if (!GetFileVersionInfoW(path, 0, size, data.data())) return false;
    void* root = nullptr;
    UINT length = 0;
    if (!VerQueryValueW(data.data(), L"\\", &root, &length)
        || length < sizeof(VS_FIXEDFILEINFO)) return false;
    const auto* version = static_cast<const VS_FIXEDFILEINFO*>(root);
    std::printf("DLL version %u.%u.%u.%u\n",
        HIWORD(version->dwFileVersionMS), LOWORD(version->dwFileVersionMS),
        HIWORD(version->dwFileVersionLS), LOWORD(version->dwFileVersionLS));
    return version->dwFileVersionMS == 0x00070003
        && version->dwFileVersionLS == 0x0000000e;
}

static LRESULT CALLBACK window_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == WM_DESTROY) PostQuitMessage(0);
    return DefWindowProcW(window, message, wparam, lparam);
}

static HWND open_window() {
    const HINSTANCE self = GetModuleHandleW(nullptr);
    WNDCLASSW cls{};
    cls.lpfnWndProc = window_proc;
    cls.hInstance = self;
    cls.lpszClassName = L"HeadwayTobiiProbe";
    cls.hbrBackground = reinterpret_cast<HBRUSH>(COLOR_WINDOW + 1);
    if (!RegisterClassW(&cls)) return nullptr;
    return CreateWindowExW(0, cls.lpszClassName,
        L"Headway Tobii probe (20 seconds)", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        CW_USEDEFAULT, CW_USEDEFAULT, 800, 480, nullptr, nullptr, self, nullptr);
}

static void print_monitor(HWND window) {
    MONITORINFOEXW info{};
    info.cbSize = sizeof(info);
    RECT rect{};
    if (!GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &info)
        || !GetWindowRect(window, &rect)) return;
    const RECT& screen = info.rcMonitor;
    std::printf("window rect %ld,%ld to %ld,%ld\n", rect.left, rect.top, rect.right, rect.bottom);
    std::printf("monitor %ls rect %ld,%ld to %ld,%ld\n",
        info.szDevice, screen.left, screen.top, screen.right, screen.bottom);
    DISPLAY_DEVICEW monitor{};
    monitor.cb = sizeof(monitor);
    for (DWORD i = 0; EnumDisplayDevicesW(info.szDevice, i, &monitor, EDD_GET_DEVICE_INTERFACE_NAME); ++i) {
        std::printf("monitor interface %ls\n", monitor.DeviceID);
        monitor = {};
        monitor.cb = sizeof(monitor);
    }
}

int wmain(int argc, wchar_t** argv) {
    std::setvbuf(stdout, nullptr, _IONBF, 0);
    const bool verify_replay = argc == 4 && std::wcscmp(argv[3], L"--verify-replay") == 0;
    if ((argc != 3 && !verify_replay)
        || (std::wcscmp(argv[2], L"window") && std::wcscmp(argv[2], L"tcp"))) {
        std::fprintf(stderr, "Usage: tobii-probe.exe <absolute path to stock Tobii DLL> window|tcp [--verify-replay]\n");
        return 2;
    }
    if (!supported_version(argv[1])) {
        std::fprintf(stderr, "Expected the shipped Tobii DLL version 7.3.0.14\n");
        return 2;
    }
    const HMODULE module = LoadLibraryExW(argv[1], nullptr,
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
    if (!module) {
        std::fprintf(stderr, "LoadLibraryExW failed (%lu). Use an absolute DLL path.\n", GetLastError());
        return 2;
    }
    const auto api = reinterpret_cast<GetApi>(GetProcAddress(module, "GetApi"));
    const auto update = reinterpret_cast<VoidCall>(GetProcAddress(module, "Update"));
    const auto shutdown = reinterpret_cast<VoidCall>(GetProcAddress(module, "Shutdown"));
    const auto track_window = reinterpret_cast<TrackWindow>(GetProcAddress(module, "TrackWindow"));
    const auto track_tracker = reinterpret_cast<TrackTracker>(GetProcAddress(module, "TrackTracker"));
    const auto initialized = reinterpret_cast<BoolCall>(GetProcAddress(module, "IsApiInitialized"));
    const auto enabled = reinterpret_cast<BoolCall>(GetProcAddress(module, "IsDeviceEnabled"));
    const auto connected = reinterpret_cast<BoolCall>(GetProcAddress(module, "IsConnected"));
    const auto latest_pose = reinterpret_cast<GetLatestHeadPose>(GetProcAddress(module, "GetLatestHeadPose"));
    const auto present = reinterpret_cast<BoolCall>(GetProcAddress(module, "IsPresent"));
    const auto view_paused = reinterpret_cast<BoolCall>(GetProcAddress(module, "GetExtendedViewPaused"));
    if (!api || !update || !shutdown || !track_window || !track_tracker
        || !initialized || !enabled || !connected || !latest_pose) {
        std::fprintf(stderr, "One or more expected 7.3.0.14 exports are missing.\n");
        return 2;
    }
    if (!api("Headway Tobii Probe", 7, 3, nullptr, nullptr, 0, false)) {
        std::fprintf(stderr, "GetApi returned null for the 7.3 ABI.\n");
        return 2;
    }
    std::puts("GetApi accepted the 7.3 ABI.");
    const HWND window = open_window();
    if (!window) {
        std::fprintf(stderr, "Could not open a probe window (%lu).\n", GetLastError());
        shutdown();
        return 2;
    }
    print_monitor(window);
    if (std::wcscmp(argv[2], L"window") == 0) {
        std::puts("Selecting by HWND.");
        track_window(window);
    } else {
        std::puts("Selecting tet-tcp://127.0.0.1 explicitly.");
        track_tracker("tet-tcp://127.0.0.1");
    }

    const auto start = GetTickCount64();
    unsigned last = 8;
    bool ever_connected = false;
    bool first_pose = true;
    unsigned pose_count = 0;
    unsigned present_count = 0;
    unsigned view_paused_count = 0;
    unsigned connected_ticks = 0;
    unsigned motion_count = 0;
    unsigned replay_directions = 0;
    bool centered_after_turns = false;
    HeadPose previous{};
    bool quit = false;
    while (!quit && GetTickCount64() - start < 20000) {
        MSG msg{};
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
            if (msg.message == WM_QUIT) {
                quit = true;
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if (quit) break;
        update();
        const unsigned status = (initialized() ? 4u : 0u)
            | (enabled() ? 2u : 0u) | (connected() ? 1u : 0u);
        if (status != last) {
            std::printf("%llu ms initialized=%u enabled=%u connected=%u\n",
                GetTickCount64() - start, status >> 2, (status >> 1) & 1, status & 1);
            last = status;
        }
        if (status & 1u) {
            ever_connected = true;
            ++connected_ticks;
            if (present && present()) ++present_count;
            if (view_paused && view_paused()) ++view_paused_count;
            HeadPose pose{};
            if (latest_pose(&pose)) {
                ++pose_count;
                if (verify_replay) {
                    constexpr float yaw = 0.34906585f;
                    constexpr float pitch = 0.17453293f;
                    constexpr float tolerance = 0.015f;
                    const float y = pose.positionAndRotation[0];
                    const float p = pose.positionAndRotation[1];
                    if (std::abs(p) < tolerance) {
                        if (std::abs(y - yaw) < tolerance) replay_directions |= 1;
                        if (std::abs(y + yaw) < tolerance) replay_directions |= 2;
                    }
                    if (std::abs(y) < tolerance) {
                        if (std::abs(p - pitch) < tolerance) replay_directions |= 4;
                        if (std::abs(p + pitch) < tolerance) replay_directions |= 8;
                        if (std::abs(p) < tolerance && replay_directions == 15) {
                            centered_after_turns = true;
                        }
                    }
                }
                if (!first_pose && std::memcmp(pose.positionAndRotation, previous.positionAndRotation,
                    sizeof(pose.positionAndRotation)) != 0) ++motion_count;
                first_pose = false;
                previous = pose;
            }
        }
        Sleep(16);
    }
    shutdown();
    if (IsWindow(window)) DestroyWindow(window);
    FreeLibrary(module);
    std::printf("summary connected_ever=%u connected_last=%u pose_reads=%u pose_changes=%u\n",
        ever_connected ? 1u : 0u, (last == 8 ? 0u : last & 1u), pose_count, motion_count);
    if (present || view_paused) {
        std::printf("signals connected_ticks=%u presence_supported=%u present_ticks=%u "
            "view_pause_supported=%u view_paused_ticks=%u\n",
            connected_ticks, present ? 1u : 0u, present_count,
            view_paused ? 1u : 0u, view_paused_count);
    }
    if (verify_replay) {
        const bool passed = ever_connected && (last & 1u) && centered_after_turns;
        std::printf("replay axes=%u of 4 centered=%u result=%s\n",
            ((replay_directions >> 0) & 1u) + ((replay_directions >> 1) & 1u)
            + ((replay_directions >> 2) & 1u) + ((replay_directions >> 3) & 1u),
            centered_after_turns ? 1u : 0u, passed ? "PASS" : "FAIL");
        return passed ? 0 : 1;
    }
    return ever_connected ? 0 : 1;
}
