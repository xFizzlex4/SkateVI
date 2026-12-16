// vise-skate: the keyboard keys of the mod ([keys] in vise-skate.ini, read once at load).
// Defaults avoid VISE Menu (F4, Insert), VISE's optional hotkeys (F5 freecam, F6 noclip) and vodka's F5-F10, `[` `]`.
// The pad chords are not here: they are fixed.
#pragma once

#ifndef WIN32_LEAN_AND_MEAN
#  define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#  define NOMINMAX
#endif
#include <windows.h>

#include <cctype>
#include <cstdio>
#include <cstdlib>
#include <string>

namespace keys {

inline int editor = VK_F3, start_stop = VK_F11, marker = VK_PRIOR, replay = VK_NEXT, rescue = VK_PAUSE;

struct Name {
    const char* text;
    int vk;
};
inline constexpr Name kNames[] = {
    {"insert", VK_INSERT}, {"delete", VK_DELETE}, {"del", VK_DELETE}, {"home", VK_HOME}, {"end", VK_END},
    {"pgup", VK_PRIOR}, {"pageup", VK_PRIOR}, {"prior", VK_PRIOR}, {"pgdn", VK_NEXT}, {"pagedown", VK_NEXT},
    {"next", VK_NEXT}, {"pause", VK_PAUSE}, {"scrolllock", VK_SCROLL}, {"numlock", VK_NUMLOCK}, {"tab", VK_TAB},
    {"space", VK_SPACE}, {"enter", VK_RETURN}, {"backspace", VK_BACK}, {"grave", VK_OEM_3}, {"backslash", VK_OEM_5},
    {"semicolon", VK_OEM_1}, {"quote", VK_OEM_7}, {"numpad0", VK_NUMPAD0}, {"numpad1", VK_NUMPAD1},
    {"numpad2", VK_NUMPAD2}, {"numpad3", VK_NUMPAD3}, {"numpad4", VK_NUMPAD4}, {"numpad5", VK_NUMPAD5},
    {"numpad6", VK_NUMPAD6}, {"numpad7", VK_NUMPAD7}, {"numpad8", VK_NUMPAD8}, {"numpad9", VK_NUMPAD9},
    {"multiply", VK_MULTIPLY}, {"divide", VK_DIVIDE}, {"decimal", VK_DECIMAL},
};

// A key name (F11, PgUp, Q, 7, Numpad1 ...) or a VK number (122, 0x7A); "0" / "off" = off. -1 = not understood.
inline int parse(std::string s) {
    while (!s.empty() && std::isspace(static_cast<unsigned char>(s.back()))) s.pop_back();
    size_t b = 0;
    while (b < s.size() && std::isspace(static_cast<unsigned char>(s[b]))) ++b;
    s = s.substr(b);
    for (char& c : s) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    if (s.empty()) return -1;
    if (s == "0" || s == "off" || s == "none") return 0;
    if (std::isdigit(static_cast<unsigned char>(s[0])) && s.size() > 1) {  // a lone digit 1-9 is that key (the key 0 is 48)
        char* end = nullptr;
        const long v = std::strtol(s.c_str(), &end, 0);
        return *end == 0 && v >= 0 && v <= 254 ? static_cast<int>(v) : -1;
    }
    if (s.size() == 1 && std::isalnum(static_cast<unsigned char>(s[0]))) return std::toupper(static_cast<unsigned char>(s[0]));
    if (s[0] == 'f' && s.size() <= 3) {
        char* end = nullptr;
        const long n = std::strtol(s.c_str() + 1, &end, 10);
        if (*end == 0 && n >= 1 && n <= 24) return VK_F1 + static_cast<int>(n) - 1;
    }
    for (const Name& n : kNames)
        if (s == n.text) return n.vk;
    return -1;
}

inline std::string name(int vk) {
    if (vk <= 0) return "off";
    if (vk >= VK_F1 && vk <= VK_F24) return "F" + std::to_string(vk - VK_F1 + 1);
    if ((vk >= '0' && vk <= '9') || (vk >= 'A' && vk <= 'Z')) return std::string(1, static_cast<char>(vk));
    for (const Name& n : kNames)
        if (n.vk == vk) return n.text;
    char b[16];
    std::snprintf(b, sizeof(b), "VK %d", vk);
    return b;
}

// One line for the log: the resolved keys, and every value that was not understood (the default is kept).
inline std::string load(const std::wstring& ini) {
    struct Row {
        const wchar_t* key;
        const char* label;
        int* value;
    } rows[] = {{L"key_editor", "editor", &editor}, {L"key_start_stop", "start/stop", &start_stop},
                {L"key_marker", "marker", &marker}, {L"key_replay", "replay", &replay}, {L"key_rescue", "rescue", &rescue}};
    std::string line = "keys:", bad;
    for (Row& r : rows) {
        wchar_t w[64] = {};
        GetPrivateProfileStringW(L"keys", r.key, L"", w, 64, ini.c_str());
        std::string v;
        for (const wchar_t* c = w; *c; ++c) v += *c < 128 ? static_cast<char>(*c) : '?';
        if (!v.empty()) {
            const int k = parse(v);
            if (k >= 0) *r.value = k;
            else bad += std::string(" '") + v + "' for " + r.label + " not understood (kept " + name(*r.value) + ");";
        }
        line += std::string(" ") + r.label + "=" + name(*r.value);
    }
    return line + (bad.empty() ? "" : " |" + bad);
}

}  // namespace keys
