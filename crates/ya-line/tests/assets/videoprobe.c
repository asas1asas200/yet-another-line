/*
 * videoprobe: the WinRT calls LINE 26.7.0.4043 makes for a video it sends as a video message, in its
 * order, on the file given, and what each gives (ya-line's ticket 59). ya-line's own test program, run
 * under ya-line's Runtime by crates/ya-line/tests/runtime_pinned.rs; not Wine code.
 *
 *   videoprobe PATH [SECONDS WIDTH HEIGHT PRECISION]
 *
 * 1. Windows.Storage.StorageFile: GetFileFromPathAsync(PATH), and the file's name, type, content type
 *    and attributes;
 * 2. Windows.Media.Editing.MediaClip: CreateFromFileAsync(the file);
 * 3. Windows.Media.Editing.MediaComposition: activated, the clip appended to its Clips, the clip's
 *    OriginalDuration read;
 * 4. the composition's GetThumbnailAsync(SECONDS from the start, WIDTH by HEIGHT, PRECISION), 1 s,
 *    500 by 280 and NearestFrame (0) unless given: its content type, its bytes read through
 *    IInputStream::ReadAsync into a Windows.Storage.Streams.Buffer, and the image decoded with WIC,
 *    its size and the colour of its centre, of the middle of its top eighth, and of its first pixel.
 *
 * Each step prints one line, `STEP hr=0x........ ...`; the probe stops at the first that fails and
 * ends with `done` when all passed. Its exit status is 0 either way, 2 for a wrong command line.
 */
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <objbase.h>
#include <wincodec.h>
#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>

typedef struct HSTRING__ *HSTRING;

/* The WinRT functions, from combase.dll. */
static HRESULT (WINAPI *pRoInitialize)(int type);
static HRESULT (WINAPI *pRoGetActivationFactory)(HSTRING class_id, REFIID iid, void **factory);
static HRESULT (WINAPI *pRoActivateInstance)(HSTRING class_id, void **instance);
static HRESULT (WINAPI *pWindowsCreateString)(const WCHAR *text, UINT32 length, HSTRING *string);
static HRESULT (WINAPI *pWindowsDeleteString)(HSTRING string);
static const WCHAR *(WINAPI *pWindowsGetStringRawBuffer)(HSTRING string, UINT32 *length);

/* The interfaces used, by IID; their methods are called by their place in the interface's table. */
DEFINE_GUID(IID_IStorageFileStatics, 0x5984c710, 0xdaf2, 0x43c8, 0x8b, 0xb4, 0xa4, 0xd3, 0xea, 0xcf, 0xd0, 0x3f);
DEFINE_GUID(IID_IStorageFile, 0xfa3f6186, 0x4214, 0x428c, 0xa6, 0x4c, 0x14, 0xc9, 0xac, 0x73, 0x15, 0xea);
DEFINE_GUID(IID_IStorageItem, 0x4207a996, 0xca2f, 0x42f7, 0xbd, 0xe8, 0x8b, 0x10, 0x45, 0x7a, 0x7f, 0x30);
DEFINE_GUID(IID_IMediaClipStatics, 0xfa402b68, 0x928f, 0x43c4, 0xbc, 0x6e, 0x78, 0x3a, 0x1a, 0x35, 0x96, 0x56);
DEFINE_GUID(IID_IMediaClip, 0x53f25366, 0x5fba, 0x3ea4, 0x86, 0x93, 0x24, 0x76, 0x18, 0x11, 0x14, 0x0a);
DEFINE_GUID(IID_IMediaComposition, 0x2e06e605, 0xdc71, 0x41d6, 0xb8, 0x37, 0x2d, 0x2b, 0xc1, 0x4a, 0x29, 0x47);
DEFINE_GUID(IID_IAsyncInfo, 0x00000036, 0x0000, 0x0000, 0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46);
DEFINE_GUID(IID_IContentTypeProvider, 0x97d098a5, 0x3b99, 0x4de9, 0x88, 0xa5, 0xe1, 0x1d, 0x2f, 0x50, 0xc7, 0x95);
DEFINE_GUID(IID_IRandomAccessStream, 0x905a0fe1, 0xbc53, 0x11df, 0x8c, 0x49, 0x00, 0x1e, 0x4f, 0xc6, 0x86, 0xda);
DEFINE_GUID(IID_IInputStream, 0x905a0fe2, 0xbc53, 0x11df, 0x8c, 0x49, 0x00, 0x1e, 0x4f, 0xc6, 0x86, 0xda);
DEFINE_GUID(IID_IBufferFactory, 0x71af914d, 0xc10f, 0x484b, 0xbc, 0x50, 0x14, 0xbc, 0x62, 0x3b, 0x3a, 0x27);
DEFINE_GUID(IID_IBufferByteAccess, 0x905a0fef, 0xbc53, 0x11df, 0x8c, 0x49, 0x00, 0x1e, 0x4f, 0xc6, 0x86, 0xda);

#define SLOT(object, index, type) ((type)((*(void ***)(object))[index]))

typedef HRESULT (WINAPI *QI_FN)(void *, REFIID, void **);
typedef ULONG (WINAPI *RELEASE_FN)(void *);
typedef HRESULT (WINAPI *GET_HSTRING_FN)(void *, HSTRING *);
typedef HRESULT (WINAPI *GET_UINT32_FN)(void *, UINT32 *);
typedef HRESULT (WINAPI *GET_INT64_FN)(void *, INT64 *);
typedef HRESULT (WINAPI *GET_UINT64_FN)(void *, UINT64 *);
typedef HRESULT (WINAPI *GET_OBJECT_FN)(void *, void **);
typedef HRESULT (WINAPI *PUT_OBJECT_FN)(void *, void *);
typedef HRESULT (WINAPI *HSTRING_OBJECT_FN)(void *, HSTRING, void **);
typedef HRESULT (WINAPI *OBJECT_OBJECT_FN)(void *, void *, void **);
typedef HRESULT (WINAPI *UINT32_OBJECT_FN)(void *, UINT32, void **);
typedef HRESULT (WINAPI *THUMBNAIL_FN)(void *, INT64, INT32, INT32, INT32, void **);
typedef HRESULT (WINAPI *READ_FN)(void *, void *, UINT32, INT32, void **);
typedef HRESULT (WINAPI *BYTES_FN)(void *, BYTE **);

static void release(void *object)
{
    if (object) SLOT(object, 2, RELEASE_FN)(object);
}

static HRESULT query(void *object, REFIID iid, void **out)
{
    return SLOT(object, 0, QI_FN)(object, iid, out);
}

/* A string of HSTRING's as UTF-8, for printing; "-" for an empty one. */
static const char *text(HSTRING string)
{
    static char buffer[4][512];
    static int next;
    char *out = buffer[next++ % 4];
    const WCHAR *raw = string ? pWindowsGetStringRawBuffer(string, NULL) : NULL;

    if (!raw || !*raw) return "-";
    WideCharToMultiByte(CP_UTF8, 0, raw, -1, out, sizeof(buffer[0]), NULL, NULL);
    return out;
}

/* The completed handler, AsyncOperationCompletedHandler<T> or AsyncOperationWithProgressCompletedHandler<T, P>,
 * which signals an event: both are IUnknown with Invoke(async, status). The operation holds a reference to it
 * until after Invoke, so it lives on the heap. */
struct handler
{
    void *vtbl;
    LONG ref;
    HANDLE done;
};

static HRESULT WINAPI handler_QueryInterface(struct handler *iface, REFIID iid, void **out)
{
    /* Its own IID is a parameterized one; the probe answers it with any other but IAsyncInfo. */
    if (IsEqualGUID(iid, &IID_IAsyncInfo))
    {
        *out = NULL;
        return E_NOINTERFACE;
    }
    InterlockedIncrement(&iface->ref);
    *out = iface;
    return S_OK;
}

static ULONG WINAPI handler_AddRef(struct handler *iface)
{
    return InterlockedIncrement(&iface->ref);
}

static ULONG WINAPI handler_Release(struct handler *iface)
{
    ULONG ref = InterlockedDecrement(&iface->ref);

    if (!ref)
    {
        CloseHandle(iface->done);
        free(iface);
    }
    return ref;
}

static HRESULT WINAPI handler_Invoke(struct handler *iface, void *async, int status)
{
    SetEvent(iface->done);
    return S_OK;
}

static void *handler_vtbl[] = {handler_QueryInterface, handler_AddRef, handler_Release, handler_Invoke};

/* Waits for the asynchronous operation to end, as C++/WinRT's get() does, through its Completed handler at
 * the slot given; then its status and error code. The status is -1 when it did not end in a minute. */
static int wait_for(void *operation, int completed_slot, HRESULT *error)
{
    struct handler *handler = malloc(sizeof(*handler));
    void *info = NULL;
    UINT32 status = 0;
    DWORD waited;
    HRESULT hr;

    *error = E_FAIL;
    handler->vtbl = handler_vtbl;
    handler->ref = 1;
    handler->done = CreateEventW(NULL, TRUE, FALSE, NULL);
    hr = SLOT(operation, completed_slot, PUT_OBJECT_FN)(operation, handler);
    waited = SUCCEEDED(hr) ? WaitForSingleObject(handler->done, 60000) : WAIT_FAILED;
    handler_Release(handler);
    if (FAILED(hr)) printf("  put_Completed hr=0x%08lx\n", (unsigned long)hr);
    if (waited != WAIT_OBJECT_0) return -1;
    if (FAILED(query(operation, &IID_IAsyncInfo, &info))) return -1;
    SLOT(info, 7, GET_UINT32_FN)(info, &status);
    SLOT(info, 8, GET_UINT32_FN)(info, (UINT32 *)error);
    release(info);
    return status;
}

/* The asynchronous operation's result once it ended, as `NAME hr=... status=...` printed; NULL when it failed. */
static void *result_of(const char *name, HRESULT hr, void *operation, int completed_slot, int results_slot)
{
    void *result = NULL;
    HRESULT error = S_OK;
    int status;

    if (FAILED(hr) || !operation)
    {
        printf("%s hr=0x%08lx\n", name, (unsigned long)hr);
        return NULL;
    }
    status = wait_for(operation, completed_slot, &error);
    if (status == 1) hr = SLOT(operation, results_slot, GET_OBJECT_FN)(operation, &result);
    else hr = status < 0 ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : error;
    release(operation);
    if (FAILED(hr) || !result)
    {
        printf("%s hr=0x%08lx status=%d\n", name, (unsigned long)hr, status);
        return NULL;
    }
    printf("%s hr=0x%08lx status=%d", name, (unsigned long)hr, status);
    return result;
}

static HSTRING string(const WCHAR *text)
{
    HSTRING string = NULL;
    pWindowsCreateString(text, wcslen(text), &string);
    return string;
}

/* The JPEG's size, and the colour of its centre, of the middle of its top eighth and of its first pixel,
 * decoded with WIC. */
static HRESULT decode(const BYTE *data, UINT32 size)
{
    IWICImagingFactory *factory = NULL;
    IWICBitmapDecoder *decoder = NULL;
    IWICBitmapFrameDecode *frame = NULL;
    IWICFormatConverter *converter = NULL;
    IStream *stream = NULL;
    BYTE centre[4] = {0}, top[4] = {0}, first[4] = {0};
    WICRect rect = {0, 0, 1, 1};
    UINT width = 0, height = 0;
    HGLOBAL global;
    HRESULT hr;

    if (!(global = GlobalAlloc(GMEM_MOVEABLE, size))) return E_OUTOFMEMORY;
    memcpy(GlobalLock(global), data, size);
    GlobalUnlock(global);
    if (SUCCEEDED(hr = CreateStreamOnHGlobal(global, TRUE, &stream))
            && SUCCEEDED(hr = CoCreateInstance(&CLSID_WICImagingFactory, NULL, CLSCTX_INPROC_SERVER,
                    &IID_IWICImagingFactory, (void **)&factory))
            && SUCCEEDED(hr = IWICImagingFactory_CreateDecoderFromStream(factory, stream, NULL,
                    WICDecodeMetadataCacheOnDemand, &decoder))
            && SUCCEEDED(hr = IWICBitmapDecoder_GetFrame(decoder, 0, &frame))
            && SUCCEEDED(hr = IWICBitmapFrameDecode_GetSize(frame, &width, &height))
            && SUCCEEDED(hr = IWICImagingFactory_CreateFormatConverter(factory, &converter))
            && SUCCEEDED(hr = IWICFormatConverter_Initialize(converter, (IWICBitmapSource *)frame,
                    &GUID_WICPixelFormat32bppBGR, WICBitmapDitherTypeNone, NULL, 0.0, WICBitmapPaletteTypeCustom))
            && SUCCEEDED(hr = IWICFormatConverter_CopyPixels(converter, &rect, 4, 4, first)))
    {
        rect.X = width / 2;
        rect.Y = height / 2;
        if (SUCCEEDED(hr = IWICFormatConverter_CopyPixels(converter, &rect, 4, 4, centre)))
        {
            rect.Y = height / 16;
            hr = IWICFormatConverter_CopyPixels(converter, &rect, 4, 4, top);
        }
    }
    if (SUCCEEDED(hr))
        printf(" image=%ux%u centre=(%u,%u,%u) top=(%u,%u,%u) corner=(%u,%u,%u)", width, height, centre[2], centre[1],
               centre[0], top[2], top[1], top[0], first[2], first[1], first[0]);
    else
        printf(" image-hr=0x%08lx", (unsigned long)hr);

    if (converter) IWICFormatConverter_Release(converter);
    if (frame) IWICBitmapFrameDecode_Release(frame);
    if (decoder) IWICBitmapDecoder_Release(decoder);
    if (factory) IWICImagingFactory_Release(factory);
    if (stream) IStream_Release(stream);
    else GlobalFree(global);
    return hr;
}

/* The thumbnail's content type, its bytes read through IInputStream::ReadAsync, and the image they hold. */
static void read_thumbnail(void *thumbnail)
{
    void *provider = NULL, *random = NULL, *input = NULL, *factory = NULL, *buffer = NULL, *access = NULL;
    void *operation = NULL, *read = NULL;
    HSTRING content_type = NULL, buffer_class;
    UINT64 size = 0;
    UINT32 length = 0;
    BYTE *bytes = NULL;
    HRESULT hr;

    if (SUCCEEDED(hr = query(thumbnail, &IID_IContentTypeProvider, &provider)))
        hr = SLOT(provider, 6, GET_HSTRING_FN)(provider, &content_type);
    printf(" content-type-hr=0x%08lx content-type=%s", (unsigned long)hr, text(content_type));
    if (SUCCEEDED(hr = query(thumbnail, &IID_IRandomAccessStream, &random)))
        hr = SLOT(random, 6, GET_UINT64_FN)(random, &size);
    printf(" size-hr=0x%08lx bytes=%llu", (unsigned long)hr, (unsigned long long)size);

    buffer_class = string(L"Windows.Storage.Streams.Buffer");
    if (SUCCEEDED(hr) && SUCCEEDED(hr = query(thumbnail, &IID_IInputStream, &input))
            && SUCCEEDED(hr = pRoGetActivationFactory(buffer_class, &IID_IBufferFactory, &factory))
            && SUCCEEDED(hr = SLOT(factory, 6, UINT32_OBJECT_FN)(factory, (UINT32)size, &buffer))
            && SUCCEEDED(hr = SLOT(input, 6, READ_FN)(input, buffer, (UINT32)size, 0, &operation)))
    {
        /* IAsyncOperationWithProgress<IBuffer, UINT32>: put_Completed is slot 8, GetResults 10. */
        HRESULT error = S_OK;
        int status = wait_for(operation, 8, &error);

        if (status != 1) hr = status < 0 ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : error;
        else if (SUCCEEDED(hr = SLOT(operation, 10, GET_OBJECT_FN)(operation, &read))
                && SUCCEEDED(hr = SLOT(read, 7, GET_UINT32_FN)(read, &length))
                && SUCCEEDED(hr = query(read, &IID_IBufferByteAccess, &access)))
            hr = SLOT(access, 3, BYTES_FN)(access, &bytes);
    }
    printf(" read-hr=0x%08lx read=%u", (unsigned long)hr, length);
    if (SUCCEEDED(hr) && bytes && length) decode(bytes, length);
    printf("\n");

    pWindowsDeleteString(buffer_class);
    pWindowsDeleteString(content_type);
    release(access);
    release(read);
    release(operation);
    release(buffer);
    release(factory);
    release(input);
    release(random);
    release(provider);
}

int wmain(int argc, wchar_t **argv)
{
    void *file_statics = NULL, *file = NULL, *item = NULL, *clip_statics = NULL, *clip = NULL, *object = NULL;
    void *composition = NULL, *clips = NULL, *thumbnail = NULL, *operation = NULL;
    HSTRING path, name = NULL, type = NULL, content_type = NULL, class_id;
    INT64 seconds = 1, original = 0, trimmed = 0, total = 0;
    INT32 width = 500, height = 280, precision = 0;
    UINT32 attributes = 0, count = 0;
    HMODULE combase;
    HRESULT hr;

    if (argc != 2 && argc != 6)
    {
        fprintf(stderr, "usage: videoprobe PATH [SECONDS WIDTH HEIGHT PRECISION]\n");
        return 2;
    }
    if (argc == 6)
    {
        seconds = _wtoi(argv[2]);
        width = _wtoi(argv[3]);
        height = _wtoi(argv[4]);
        precision = _wtoi(argv[5]);
    }
    setvbuf(stdout, NULL, _IONBF, 0);

    combase = LoadLibraryW(L"combase.dll");
    pRoInitialize = (void *)GetProcAddress(combase, "RoInitialize");
    pRoGetActivationFactory = (void *)GetProcAddress(combase, "RoGetActivationFactory");
    pRoActivateInstance = (void *)GetProcAddress(combase, "RoActivateInstance");
    pWindowsCreateString = (void *)GetProcAddress(combase, "WindowsCreateString");
    pWindowsDeleteString = (void *)GetProcAddress(combase, "WindowsDeleteString");
    pWindowsGetStringRawBuffer = (void *)GetProcAddress(combase, "WindowsGetStringRawBuffer");
    pRoInitialize(1 /* RO_INIT_MULTITHREADED */);
    printf("bits=%d\n", (int)sizeof(void *) * 8);

    /* 1. The file. */
    class_id = string(L"Windows.Storage.StorageFile");
    hr = pRoGetActivationFactory(class_id, &IID_IStorageFileStatics, &file_statics);
    pWindowsDeleteString(class_id);
    printf("storage-file-statics hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;
    path = string(argv[1]);
    hr = SLOT(file_statics, 6, HSTRING_OBJECT_FN)(file_statics, path, &operation);
    pWindowsDeleteString(path);
    /* IAsyncOperation<T>: put_Completed is slot 6, GetResults 8. */
    if (!(file = result_of("get-file", hr, operation, 6, 8))) goto done;
    SLOT(file, 6, GET_HSTRING_FN)(file, &type);
    SLOT(file, 7, GET_HSTRING_FN)(file, &content_type);
    if (SUCCEEDED(query(file, &IID_IStorageItem, &item)))
    {
        SLOT(item, 11, GET_HSTRING_FN)(item, &name);
        SLOT(item, 13, GET_UINT32_FN)(item, &attributes);
    }
    printf(" name=%s type=%s content-type=%s attributes=0x%x\n", text(name), text(type), text(content_type), attributes);

    /* 2. The clip. */
    class_id = string(L"Windows.Media.Editing.MediaClip");
    hr = pRoGetActivationFactory(class_id, &IID_IMediaClipStatics, &clip_statics);
    pWindowsDeleteString(class_id);
    printf("media-clip-statics hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;
    hr = SLOT(clip_statics, 7, OBJECT_OBJECT_FN)(clip_statics, file, &operation);
    if (!(clip = result_of("create-clip", hr, operation, 6, 8))) goto done;
    printf("\n");

    /* 3. The composition, the clip in its clips, and the clip's duration. */
    class_id = string(L"Windows.Media.Editing.MediaComposition");
    if (SUCCEEDED(hr = pRoActivateInstance(class_id, &object)))
    {
        hr = query(object, &IID_IMediaComposition, &composition);
        release(object);
    }
    pWindowsDeleteString(class_id);
    printf("media-composition hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;
    if (SUCCEEDED(hr = SLOT(composition, 7, GET_OBJECT_FN)(composition, &clips))
            && SUCCEEDED(hr = SLOT(clips, 13, PUT_OBJECT_FN)(clips, clip)))
        hr = SLOT(clips, 7, GET_UINT32_FN)(clips, &count);
    printf("clips-append hr=0x%08lx size=%u\n", (unsigned long)hr, count);
    if (FAILED(hr)) goto done;
    hr = SLOT(clip, 10, GET_INT64_FN)(clip, &original);
    SLOT(clip, 11, GET_INT64_FN)(clip, &trimmed);
    SLOT(composition, 6, GET_INT64_FN)(composition, &total);
    printf("original-duration hr=0x%08lx value=%lld trimmed=%lld composition=%lld\n", (unsigned long)hr,
           (long long)original, (long long)trimmed, (long long)total);
    if (FAILED(hr)) goto done;

    /* 4. The thumbnail. */
    hr = SLOT(composition, 12, THUMBNAIL_FN)(composition, seconds * 10000000, width, height, precision, &operation);
    if (!(thumbnail = result_of("thumbnail", hr, operation, 6, 8))) goto done;
    read_thumbnail(thumbnail);
    printf("done\n");

done:
    pWindowsDeleteString(name);
    pWindowsDeleteString(type);
    pWindowsDeleteString(content_type);
    release(thumbnail);
    release(clips);
    release(composition);
    release(clip);
    release(clip_statics);
    release(item);
    release(file);
    release(file_statics);
    fflush(stdout);
    return 0;
}
