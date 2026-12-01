// NimbusHook.dll: loaded into Explorer by Nimbus's helper through a standard message hook (the way Open-Shell does it).
// Explorer opens Start when its desktop or taskbar thread gets WM_SYSCOMMAND / SC_TASKLIST (Windows key, Ctrl+Esc).
// While Nimbus claims Start, that command is handed to Nimbus instead, so the Windows key opens Nimbus even when it was
// pressed in a game or an app running as administrator, which Nimbus's own keyboard hook can't see.
// Without Nimbus (or when it asks for Windows' own Start) nothing changes: Start opens as usual.
// Build: x86_64-w64-mingw32-gcc -O2 -shared -s -static-libgcc -o NimbusHook.dll NimbusHook.c -luser32
#include <windows.h>

#define WM_NIMBUS_START (WM_APP + 1)

static WNDPROC origTray = NULL, origDesk = NULL;
static volatile LONG pinned = 0;
static BOOL doneTray = FALSE, doneDesk = FALSE;

// Nimbus's helper owns this window and sets "NimbusClaim" on it while its dock replaces the taskbar
static BOOL Claim(void) {
  HWND nimbus = FindWindowW(L"NimbusHookTarget", NULL);
  if (!nimbus || !GetPropW(nimbus, L"NimbusClaim")) return FALSE;
  PostMessageW(nimbus, WM_NIMBUS_START, 0, 0);
  return TRUE;
}

static BOOL IsStart(UINT m, WPARAM w) { return m == WM_SYSCOMMAND && (w & 0xFFF0) == SC_TASKLIST; }

static LRESULT CALLBACK TrayProc(HWND h, UINT m, WPARAM w, LPARAM l) {
  if (IsStart(m, w) && Claim()) return 0;
  return CallWindowProcW(origTray, h, m, w, l);
}
static LRESULT CALLBACK DeskProc(HWND h, UINT m, WPARAM w, LPARAM l) {
  if (IsStart(m, w) && Claim()) return 0;
  return CallWindowProcW(origDesk, h, m, w, l);
}

// the window of this class that this Explorer thread owns
static HWND Owned(LPCWSTR cls) {
  HWND h = NULL;
  DWORD me = GetCurrentProcessId(), tid = GetCurrentThreadId();
  while ((h = FindWindowExW(NULL, h, cls, NULL)) != NULL) {
    DWORD pid = 0;
    if (GetWindowThreadProcessId(h, &pid) == tid && pid == me) return h;
  }
  return NULL;
}

// sent commands go through the window procedure: subclass once per window (a newer Nimbus finds the mark and skips it)
static BOOL Subclass(LPCWSTR cls, WNDPROC proc, WNDPROC *orig) {
  HWND h = Owned(cls);
  if (!h) return FALSE;
  if (GetPropW(h, L"NimbusHooked")) return TRUE;
  // stay loaded as long as Explorer runs: the window must never call into an unloaded procedure
  if (InterlockedCompareExchange(&pinned, 1, 0) == 0) {
    HMODULE self;
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, (LPCWSTR)(void *)Subclass, &self);
  }
  SetPropW(h, L"NimbusHooked", (HANDLE)1);
  *orig = (WNDPROC)SetWindowLongPtrW(h, GWLP_WNDPROC, (LONG_PTR)proc);
  return TRUE;
}

__declspec(dllexport) LRESULT CALLBACK GetMsgProc(int code, WPARAM w, LPARAM l) {
  if (code >= 0) {
    if (!doneTray) doneTray = Subclass(L"Shell_TrayWnd", TrayProc, &origTray);
    if (!doneDesk) doneDesk = Subclass(L"Progman", DeskProc, &origDesk);
    // posted commands (the Windows key) are dropped before they're dispatched
    MSG *msg = (MSG *)l;
    if (w == PM_REMOVE && IsStart(msg->message, msg->wParam) && Claim()) msg->message = WM_NULL;
  }
  return CallNextHookEx(NULL, code, w, l);
}

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID reserved) {
  if (reason == DLL_PROCESS_ATTACH) DisableThreadLibraryCalls(inst);
  return TRUE;
}
