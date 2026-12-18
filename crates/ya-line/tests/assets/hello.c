/* A trivial Windows program for the Runtime test: it opens a window, says so on standard output
 * with its own width in bits, keeps the window for a few seconds and exits. Built as a 64-bit
 * program with x86_64-w64-mingw32-gcc and as a 32-bit one with i686-w64-mingw32-gcc. */
#include <stdio.h>
#include <windows.h>

static LRESULT CALLBACK window_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam)
{
    return DefWindowProcW(window, message, wparam, lparam);
}

int main(void)
{
    WNDCLASSW class = {0};
    HWND window;
    DWORD end;
    MSG message;

    class.lpfnWndProc = window_proc;
    class.hInstance = GetModuleHandleW(NULL);
    class.lpszClassName = L"YaLineRuntimeProbe";
    if (!RegisterClassW(&class))
        return 2;
    window = CreateWindowExW(0, L"YaLineRuntimeProbe", L"ya-line runtime probe",
                             WS_OVERLAPPEDWINDOW,
                             0, 0, 320, 200, NULL, NULL, class.hInstance, NULL);
    if (!window)
        return 3;
    ShowWindow(window, SW_SHOW);
    UpdateWindow(window);
    printf("window-shown bits=%d\n", (int)(sizeof(void *) * 8));
    fflush(stdout);
    end = GetTickCount() + 5000;
    while (GetTickCount() < end) {
        while (PeekMessageW(&message, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        Sleep(20);
    }
    DestroyWindow(window);
    printf("done\n");
    return 0;
}
