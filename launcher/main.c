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
	/* An update is running (the update window writes update.lock): don't start a second Floppa Studio
	   that would lock the files being replaced. The update starts Floppa Studio by itself when done. */
	{
		wchar_t lock[MAX_PATH * 2];
		WIN32_FILE_ATTRIBUTE_DATA fa;
		*slash = 0;
		swprintf(lock, MAX_PATH * 2, L"%ls\\update.lock", dir);
		*slash = L'\\';
		if (GetFileAttributesExW(lock, GetFileExInfoStandard, &fa)) {
			FILETIME now;
			GetSystemTimeAsFileTime(&now);
			ULONGLONG age = (((ULONGLONG)now.dwHighDateTime << 32) | now.dwLowDateTime) -
					(((ULONGLONG)fa.ftLastWriteTime.dwHighDateTime << 32) | fa.ftLastWriteTime.dwLowDateTime);
			if (age < 15ULL * 60 * 10000000ULL) { /* younger than 15 minutes */
				MessageBoxW(NULL, L"Floppa Studio is updating right now. It starts by itself when the update is done.",
					    L"Floppa Studio", MB_ICONINFORMATION);
				return 0;
			}
		}
	}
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
