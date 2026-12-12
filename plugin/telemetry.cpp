// GTA6RPC telemetry plugin: writes "vehicle"+speed km/h, or "foot", to
// telemetry.txt beside this .asi, once a second. GTA6RPC (Rust) reads it;
// absence means binary presence.
// shortcut: build 1.0.2.1 only, ViceHook binds natives per game build.
// Build (MSVC x64, repo root):
//   cl /LD /EHsc /I ViceHook-0.6.1-windows-x64\SDK\inc plugin\telemetry.cpp
//      /Fe:plugin\telemetry.asi /link ViceHook-0.6.1-windows-x64\SDK\lib\ViceHook.lib
#include "natives.h"

#include <cmath>
#include <filesystem>
#include <fstream>
#include <string>

static HMODULE g_module = nullptr;

static void writeState(const char* token, int kmh) {
    wchar_t path[MAX_PATH];
    if (GetModuleFileNameW(g_module, path, MAX_PATH) == 0) return;
    std::filesystem::path target = std::filesystem::path(path).parent_path() / L"telemetry.txt";
    std::filesystem::path tmp = target;
    tmp += L".tmp";
    {
        std::ofstream out(tmp, std::ios::binary | std::ios::trunc);
        if (!out) return;
        out << token << "\n";
        if (kmh >= 0) out << kmh << "\n";
    }
    MoveFileExW(tmp.c_str(), target.c_str(), MOVEFILE_REPLACE_EXISTING);
}

static void scriptMain() {
    if (!nativeExists(0xE5D157829F6B52FEull) || !nativeExists(0x6C660BB25792A0F9ull)) {
        logLine("GTA6RPC telemetry: native missing on this build, disabled");
        return;
    }
    // shortcut: speed is coords delta over the ~1s WAIT, approximate;
    // upgrade = exact timestamps, or a verified velocity native.
    bool hasLoading = nativeExists(0x6F9A64F38E2B40A7ull); // DLC::GET_IS_LOADING_SCREEN_ACTIVE
    Vector3 prev;
    bool havePrev = false;
    for (;;) {
        if (hasLoading && DLC::GET_IS_LOADING_SCREEN_ACTIVE()) {
            writeState("loading", -1);
            WAIT(1000);
            continue;
        }
        Ped me = PLAYER::PLAYER_PED_ID();
        if (me.valid()) {
            Vehicle veh = PED::GET_VEHICLE_PED_IS_USING(me, FALSE);
            Vector3 pos = ENTITY::GET_ENTITY_COORDS(me, FALSE);
            int kmh = -1;
            if (veh.valid() && havePrev) {
                float dx = pos.x - prev.x, dy = pos.y - prev.y, dz = pos.z - prev.z;
                kmh = (int)(sqrtf(dx * dx + dy * dy + dz * dz) * 3.6f + 0.5f);
            }
            prev = pos;
            havePrev = true;
            writeState(veh.valid() ? "vehicle" : "foot", kmh);
        } else {
            havePrev = false;
        }
        WAIT(1000);
    }
}

BOOL APIENTRY DllMain(HMODULE module, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(module);
        g_module = module;
        scriptRegister(module, scriptMain);
    }
    if (reason == DLL_PROCESS_DETACH) scriptUnregister(module);
    return TRUE;
}
