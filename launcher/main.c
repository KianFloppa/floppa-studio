/* Floppa Studio launcher: FloppaStudio.exe in the main folder starts bin\64bit\FloppaStudio.exe
 * in its own folder (OBS needs that as its working folder) and passes every argument on. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <wchar.h>

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE prev, PWSTR args, int show)
{
	(void)inst; (void)prev; (void)show;
	wchar_t dir[MAX_PATH * 2], exe[MAX_PATH * 2], *cmd, *slash;
	DWORD n = GetModuleFileNameW(NULL, dir, MAX_PATH * 2);
	if (n == 0 || n >= MAX_PATH * 2)
		return 1;
	slash = wcsrchr(dir, L'\\');
	if (!slash)
		return 1;
	wcscpy(slash, L"\\bin\\64bit");
	swprintf(exe, MAX_PATH * 2, L"%ls\\FloppaStudio.exe", dir);
	size_t len = wcslen(exe) + wcslen(args) + 8;
	cmd = (wchar_t *)HeapAlloc(GetProcessHeap(), 0, len * sizeof(wchar_t));
	if (!cmd)
		return 1;
	swprintf(cmd, len, L"\"%ls\" %ls", exe, args);
	STARTUPINFOW si = {sizeof(si)};
	PROCESS_INFORMATION pi;
	if (!CreateProcessW(exe, cmd, NULL, NULL, FALSE, 0, NULL, dir, &si, &pi)) {
		MessageBoxW(NULL, L"bin\\64bit\\FloppaStudio.exe was not found. Unzip the whole Floppa Studio folder and start FloppaStudio.exe from there.",
			    L"Floppa Studio", MB_ICONERROR);
		return 1;
	}
	CloseHandle(pi.hThread);
	CloseHandle(pi.hProcess);
	return 0;
}
