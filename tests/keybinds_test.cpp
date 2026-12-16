#include "keybinds.hpp"
#include <cassert>
#include <cstdio>
#include <fstream>
int main(){
 assert(keys::parse("F11")==VK_F11 && keys::parse(" pgup ")==VK_PRIOR && keys::parse("PgDn")==VK_NEXT);
 assert(keys::parse("Pause")==VK_PAUSE && keys::parse("q")=='Q' && keys::parse("7")=='7');
 assert(keys::parse("0")==0 && keys::parse("off")==0 && keys::parse("122")==VK_F11 && keys::parse("0x7A")==VK_F11);
 assert(keys::parse("")==-1 && keys::parse("F25")==-1 && keys::parse("banana")==-1 && keys::parse("300")==-1);
 for(int vk:std::initializer_list<int>{VK_F1,VK_F11,VK_F24,VK_PRIOR,VK_NEXT,VK_PAUSE,'Q','7',VK_INSERT})assert(keys::parse(keys::name(vk))==vk);
 // defaults without a [keys] block, then overrides, off, and a bad value that keeps the default
 const std::wstring ini=std::wstring(L"keybinds_test.ini");
 std::remove("keybinds_test.ini");
 std::string l=keys::load(ini);
 assert(keys::start_stop==VK_F11 && keys::editor==VK_F3 && keys::marker==VK_PRIOR && keys::replay==VK_NEXT && keys::rescue==VK_PAUSE);
 assert(l=="keys: editor=F3 start/stop=F11 marker=pgup replay=pgdn rescue=pause");
 {std::ofstream("keybinds_test.ini")<<"[keys]\nkey_start_stop=F12\nkey_marker=0\nkey_replay=0x75\nkey_rescue=oops\n";}
 wchar_t full[MAX_PATH];GetFullPathNameW(ini.c_str(),MAX_PATH,full,nullptr);
 l=keys::load(full);
 assert(keys::start_stop==VK_F12 && keys::marker==0 && keys::replay==VK_F6 && keys::rescue==VK_PAUSE);
 assert(l.find("rescue=pause")!=std::string::npos && l.find("'oops' for rescue")!=std::string::npos && l.find("marker=off")!=std::string::npos);
 std::remove("keybinds_test.ini");
 puts("keybinds ok");
}
