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
 *    its size and the colour of its centre, of the middle of its top eighth, and of its first pixel;
 * 5. Windows.Graphics.Imaging.BitmapDecoder: CreateAsync(the picture's stream, from its start), its
 *    frame count, and its frame's format, alpha mode, resolution and size, read through the decoder
 *    and through GetFrameAsync(0); the frame's pixels from GetPixelDataAsync, those of half its size
 *    turned a quarter clockwise as R G B A from GetPixelDataTransformedAsync with a BitmapTransform,
 *    and the frame as a SoftwareBitmap, read through its locked buffer; then a decoder of the same
 *    picture made through a stream of the probe's own, as another library's stream would be;
 * 6. the picture saved, as LINE asks next: Windows.Storage.StorageFolder's GetFolderFromPathAsync on
 *    the temporary folder, a folder made in it, a JPEG written there through a file's OpenAsync by
 *    BitmapEncoder's CreateForTranscodingAsync and FlushAsync, and a PNG of half the size from the
 *    pixels through CreateAsync, its BitmapTransform and SetPixelData; each read back through the
 *    folder's GetFileAsync, the file's OpenReadAsync and the decoder; the JPEG copied and the copy
 *    renamed; and the folder deleted with what it holds, after which it cannot be found;
 * 7. the clip transcoded, as LINE asks next: ApiInformation's IsMethodPresent for MediaEncodingProfile's
 *    CreateMp4; MediaEncodingProfile's CreateFromFileAsync on the clip; CreateMp4 of Vga set as LINE
 *    sets its profile, here to half the clip's size, 24 frames a second and one channel;
 *    MediaTranscoder's PrepareFileTranscodeAsync into a file of a folder of its own, and
 *    TranscodeAsync with a progress handler; then the result read back, its profile and, through
 *    MediaClip, its duration; a copy of it where VIDEOPROBE_KEEP names, when it is set, for the test
 *    to hear its sound; and the folder deleted.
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
DEFINE_GUID(IID_IInspectable, 0xaf86e2e0, 0xb12d, 0x4c6a, 0x9c, 0x5a, 0xd7, 0xaa, 0x65, 0x10, 0x1e, 0x90);
DEFINE_GUID(IID_IBitmapDecoderStatics, 0x438ccb26, 0xbcef, 0x4e95, 0xba, 0xd6, 0x23, 0xa8, 0x22, 0xe5, 0x8d, 0x01);
DEFINE_GUID(IID_IBitmapFrame, 0x72a49a1c, 0x8081, 0x438d, 0x91, 0xbc, 0x94, 0xec, 0xfc, 0x81, 0x85, 0xc6);
DEFINE_GUID(IID_IBitmapFrameWithSoftwareBitmap, 0xfe287c9a, 0x420c, 0x4963, 0x87, 0xad, 0x69, 0x14, 0x36, 0xe0, 0x83,
        0x83);
DEFINE_GUID(IID_IBitmapTransform, 0xae755344, 0xe268, 0x4d35, 0xad, 0xcf, 0xe9, 0x95, 0xd3, 0x1a, 0x8d, 0x34);
DEFINE_GUID(IID_IMemoryBuffer, 0xfbc4dd2a, 0x245b, 0x11e4, 0xaf, 0x98, 0x68, 0x94, 0x23, 0x26, 0x0c, 0xf8);
DEFINE_GUID(IID_IMemoryBufferByteAccess, 0x5b0d3235, 0x4dba, 0x4d44, 0x86, 0x5e, 0x8f, 0x1d, 0x0e, 0x4f, 0xd0, 0x4d);
DEFINE_GUID(IID_IStorageFolderStatics, 0x08f327ff, 0x85d5, 0x48b9, 0xae, 0xe9, 0x28, 0x51, 0x1e, 0x33, 0x9f, 0x9f);
DEFINE_GUID(IID_IBitmapEncoderStatics, 0xa74356a7, 0xa4e4, 0x4eb9, 0x8e, 0x40, 0x56, 0x4d, 0xe7, 0xe1, 0xcc, 0xb2);
DEFINE_GUID(IID_IRandomAccessStreamReference, 0x33ee3134, 0x1dd6, 0x4e3a, 0x80, 0x67, 0xd1, 0xc1, 0x62, 0xe8, 0x64,
        0x2b);
DEFINE_GUID(IID_IClosable, 0x30d5a829, 0x7fa4, 0x4026, 0x83, 0xbb, 0xd7, 0x5b, 0xae, 0x4e, 0xa9, 0x9e);
DEFINE_GUID(IID_IApiInformationStatics, 0x997439fe, 0xf681, 0x4a11, 0xb4, 0x16, 0xc1, 0x3a, 0x47, 0xe8, 0xba, 0x36);
DEFINE_GUID(IID_IMediaEncodingProfileStatics, 0x197f352c, 0x2ede, 0x4a45, 0xa8, 0x96, 0x81, 0x7a, 0x48, 0x54, 0xf8,
        0xfe);
DEFINE_GUID(IID_IMediaEncodingProperties, 0xb4002af6, 0xacd4, 0x4e5a, 0xa2, 0x4b, 0x5d, 0x74, 0x98, 0xa8, 0xb8, 0xc4);
DEFINE_GUID(IID_IMediaTranscoder, 0x190c99d2, 0xa0aa, 0x4d34, 0x86, 0xbc, 0xee, 0xd1, 0xb1, 0x2c, 0x2f, 0x5b);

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
typedef HRESULT (WINAPI *GET_IIDS_FN)(void *, ULONG *, IID **);
typedef HRESULT (WINAPI *GET_INT32_FN)(void *, INT32 *);
typedef HRESULT (WINAPI *GET_DOUBLE_FN)(void *, double *);
typedef HRESULT (WINAPI *GET_BYTE_FN)(void *, BYTE *);
typedef HRESULT (WINAPI *PUT_UINT32_FN)(void *, UINT32);
typedef HRESULT (WINAPI *PUT_UINT64_FN)(void *, UINT64);
typedef HRESULT (WINAPI *UINT64_OBJECT_FN)(void *, UINT64, void **);
typedef HRESULT (WINAPI *INT32_OBJECT_FN)(void *, INT32, void **);
typedef HRESULT (WINAPI *DETACH_FN)(void *, UINT32 *, BYTE **);
typedef HRESULT (WINAPI *TRANSFORMED_FN)(void *, INT32, INT32, void *, INT32, INT32, void **);
typedef HRESULT (WINAPI *GET_BUFFER_FN)(void *, BYTE **, UINT32 *);
typedef HRESULT (WINAPI *VOID_FN)(void *);
typedef HRESULT (WINAPI *GET_GUID_FN)(void *, GUID *);
typedef HRESULT (WINAPI *HSTRING_INT32_OBJECT_FN)(void *, HSTRING, INT32, void **);
typedef HRESULT (WINAPI *GUID_OBJECT_OBJECT_FN)(void *, GUID, void *, void **);
typedef HRESULT (WINAPI *OBJECT_OBJECT_OBJECT_FN)(void *, void *, void *, void **);
typedef HRESULT (WINAPI *OBJECT_HSTRING_INT32_OBJECT_FN)(void *, void *, HSTRING, INT32, void **);
typedef HRESULT (WINAPI *SET_PIXEL_DATA_FN)(void *, INT32, INT32, UINT32, UINT32, double, double, UINT32, const BYTE *);
typedef HRESULT (WINAPI *HSTRING_HSTRING_BYTE_FN)(void *, HSTRING, HSTRING, BYTE *);
typedef HRESULT (WINAPI *OBJECT_OBJECT_OBJECT_OBJECT_FN)(void *, void *, void *, void *, void **);

/* BitmapPlaneDescription. */
struct plane
{
    INT32 start;
    INT32 width;
    INT32 height;
    INT32 stride;
};

static void release(void *object)
{
    if (object) SLOT(object, 2, RELEASE_FN)(object);
}

static void add_ref(void *object)
{
    SLOT(object, 1, RELEASE_FN)(object);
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

/* A stream of the probe's own, as another library's stream would be to the decoder: an IRandomAccessStream
 * that hands each call to the stream it wraps, and the stream's other interfaces as the stream's own. */
struct wrapper
{
    void *vtbl;
    LONG ref;
    void *inner;
};

static HRESULT WINAPI wrapper_QueryInterface(struct wrapper *iface, REFIID iid, void **out)
{
    if (IsEqualGUID(iid, &IID_IUnknown) || IsEqualGUID(iid, &IID_IInspectable)
            || IsEqualGUID(iid, &IID_IRandomAccessStream))
    {
        InterlockedIncrement(&iface->ref);
        *out = iface;
        return S_OK;
    }
    return query(iface->inner, iid, out);
}

static ULONG WINAPI wrapper_AddRef(struct wrapper *iface)
{
    return InterlockedIncrement(&iface->ref);
}

static ULONG WINAPI wrapper_Release(struct wrapper *iface)
{
    ULONG ref = InterlockedDecrement(&iface->ref);

    if (!ref)
    {
        release(iface->inner);
        free(iface);
    }
    return ref;
}

static HRESULT WINAPI wrapper_GetIids(struct wrapper *iface, ULONG *count, IID **iids)
{
    return SLOT(iface->inner, 3, GET_IIDS_FN)(iface->inner, count, iids);
}

static HRESULT WINAPI wrapper_GetRuntimeClassName(struct wrapper *iface, HSTRING *name)
{
    return SLOT(iface->inner, 4, GET_HSTRING_FN)(iface->inner, name);
}

static HRESULT WINAPI wrapper_GetTrustLevel(struct wrapper *iface, UINT32 *level)
{
    return SLOT(iface->inner, 5, GET_UINT32_FN)(iface->inner, level);
}

static HRESULT WINAPI wrapper_get_Size(struct wrapper *iface, UINT64 *value)
{
    return SLOT(iface->inner, 6, GET_UINT64_FN)(iface->inner, value);
}

static HRESULT WINAPI wrapper_put_Size(struct wrapper *iface, UINT64 value)
{
    return SLOT(iface->inner, 7, PUT_UINT64_FN)(iface->inner, value);
}

static HRESULT WINAPI wrapper_GetInputStreamAt(struct wrapper *iface, UINT64 position, void **stream)
{
    return SLOT(iface->inner, 8, UINT64_OBJECT_FN)(iface->inner, position, stream);
}

static HRESULT WINAPI wrapper_GetOutputStreamAt(struct wrapper *iface, UINT64 position, void **stream)
{
    return SLOT(iface->inner, 9, UINT64_OBJECT_FN)(iface->inner, position, stream);
}

static HRESULT WINAPI wrapper_get_Position(struct wrapper *iface, UINT64 *value)
{
    return SLOT(iface->inner, 10, GET_UINT64_FN)(iface->inner, value);
}

static HRESULT WINAPI wrapper_Seek(struct wrapper *iface, UINT64 position)
{
    return SLOT(iface->inner, 11, PUT_UINT64_FN)(iface->inner, position);
}

static HRESULT WINAPI wrapper_CloneStream(struct wrapper *iface, void **stream)
{
    return SLOT(iface->inner, 12, GET_OBJECT_FN)(iface->inner, stream);
}

static HRESULT WINAPI wrapper_get_CanRead(struct wrapper *iface, BYTE *value)
{
    return SLOT(iface->inner, 13, GET_BYTE_FN)(iface->inner, value);
}

static HRESULT WINAPI wrapper_get_CanWrite(struct wrapper *iface, BYTE *value)
{
    return SLOT(iface->inner, 14, GET_BYTE_FN)(iface->inner, value);
}

static void *wrapper_vtbl[] =
{
    wrapper_QueryInterface, wrapper_AddRef, wrapper_Release, wrapper_GetIids, wrapper_GetRuntimeClassName,
    wrapper_GetTrustLevel, wrapper_get_Size, wrapper_put_Size, wrapper_GetInputStreamAt, wrapper_GetOutputStreamAt,
    wrapper_get_Position, wrapper_Seek, wrapper_CloneStream, wrapper_get_CanRead, wrapper_get_CanWrite,
};

/* The colour of the pixel at x, y of 4-byte pixels, B G R A unless rgba, stride bytes a row, printed as
 * ` name=(r,g,b,a)`. */
static void print_pixel(const char *name, const BYTE *pixels, UINT32 stride, UINT32 x, UINT32 y, BOOL rgba)
{
    const BYTE *pixel = pixels + (SIZE_T)y * stride + (SIZE_T)x * 4;

    printf(" %s=(%u,%u,%u,%u)", name, rgba ? pixel[0] : pixel[2], pixel[1], rgba ? pixel[2] : pixel[0], pixel[3]);
}

/* The size of the frame of a decoder or a BitmapFrame, printed as ` size=WxH`; FALSE when it has none. */
static BOOL frame_size(void *object, UINT32 *width, UINT32 *height)
{
    void *frame = NULL;
    HRESULT hr;

    *width = *height = 0;
    if (SUCCEEDED(hr = query(object, &IID_IBitmapFrame, &frame))
            && SUCCEEDED(hr = SLOT(frame, 12, GET_UINT32_FN)(frame, width)))
        hr = SLOT(frame, 13, GET_UINT32_FN)(frame, height);
    release(frame);
    if (FAILED(hr)) printf(" frame-hr=0x%08lx\n", (unsigned long)hr);
    else printf(" size=%ux%u\n", *width, *height);
    return SUCCEEDED(hr) && *width && *height;
}

/* An IAsyncAction's end, as `NAME hr=... status=...` printed; its error code, or S_OK. IAsyncAction: put_Completed is
 * slot 6, GetResults 8. */
static HRESULT action_result(const char *name, HRESULT hr, void *action)
{
    HRESULT error = S_OK;
    int status = -1;

    if (SUCCEEDED(hr) && action)
    {
        status = wait_for(action, 6, &error);
        if (status == 1) hr = SLOT(action, 8, VOID_FN)(action);
        else hr = status < 0 ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : error;
    }
    release(action);
    printf("%s hr=0x%08lx status=%d", name, (unsigned long)hr, status);
    return hr;
}

/* The name of a storage item, as ` name=...` printed. IStorageItem: Name is slot 11. */
static void print_name(void *object)
{
    HSTRING name = NULL;
    void *item = NULL;

    if (SUCCEEDED(query(object, &IID_IStorageItem, &item))) SLOT(item, 11, GET_HSTRING_FN)(item, &name);
    printf(" name=%s", text(name));
    pWindowsDeleteString(name);
    release(item);
}

/* Closes a stream. IClosable: Close is slot 6. */
static void close_stream(void *stream)
{
    void *closable = NULL;

    if (SUCCEEDED(query(stream, &IID_IClosable, &closable))) SLOT(closable, 6, VOID_FN)(closable);
    release(closable);
}

/* A file of the folder opened for reading and writing, as `NAME-file` and `NAME-open` lines begin, the first ended.
 * IStorageFolder: CreateFileAsync is slot 7; IStorageFile: OpenAsync 8; IRandomAccessStream: CanRead 13,
 * CanWrite 14. */
static void *create_and_open(void *folder, const WCHAR *file_name, const char *name)
{
    char label[32];
    void *operation = NULL, *file, *stream;
    HSTRING string_name = string(file_name);
    BYTE can_read = 0, can_write = 0;
    HRESULT hr;

    sprintf(label, "%s-file", name);
    hr = SLOT(folder, 7, HSTRING_INT32_OBJECT_FN)(folder, string_name, 1 /* ReplaceExisting */, &operation);
    pWindowsDeleteString(string_name);
    if (!(file = result_of(label, hr, operation, 6, 8))) return NULL;
    print_name(file);
    printf("\n");
    sprintf(label, "%s-open", name);
    hr = SLOT(file, 8, INT32_OBJECT_FN)(file, 1 /* ReadWrite */, &operation);
    release(file);
    if (!(stream = result_of(label, hr, operation, 6, 8))) return NULL;
    SLOT(stream, 13, GET_BYTE_FN)(stream, &can_read);
    SLOT(stream, 14, GET_BYTE_FN)(stream, &can_write);
    printf(" can-read=%u can-write=%u", can_read, can_write);
    return stream;
}

/* Flushes an encoder and prints the size the stream then has, as a `NAME-flush` line. IBitmapEncoder: FlushAsync is
 * slot 19; IRandomAccessStream: Size 6. */
static BOOL flush_encoder(void *encoder, void *stream, const char *name)
{
    char label[32];
    void *action = NULL;
    UINT64 size = 0;
    HRESULT hr;

    sprintf(label, "%s-flush", name);
    hr = SLOT(encoder, 19, GET_OBJECT_FN)(encoder, &action);
    hr = action_result(label, hr, action);
    SLOT(stream, 6, GET_UINT64_FN)(stream, &size);
    printf(" bytes=%llu\n", (unsigned long long)size);
    close_stream(stream);
    return SUCCEEDED(hr) && size;
}

/* A file of the folder read back: its content type, and the image the decoder reads from it, its size, alpha mode
 * and the colour of its centre, as a `read-NAME` line. IStorageFolder: GetFileAsync is slot 10;
 * IRandomAccessStreamReference: OpenReadAsync 6; IContentTypeProvider: ContentType 6. */
static void *read_back(void *decoder_statics, void *folder, const WCHAR *file_name, const char *name)
{
    void *operation = NULL, *file, *reference = NULL, *stream = NULL, *random = NULL, *provider = NULL, *decoder = NULL;
    void *frame = NULL, *pixels = NULL;
    UINT32 width = 0, height = 0, size = 0;
    HSTRING string_name = string(file_name), content_type = NULL;
    INT32 alpha = -1;
    BYTE *data = NULL;
    char label[32];
    HRESULT hr;

    sprintf(label, "saved-%s", name);
    hr = SLOT(folder, 10, HSTRING_OBJECT_FN)(folder, string_name, &operation);
    pWindowsDeleteString(string_name);
    if (!(file = result_of(label, hr, operation, 6, 8))) return NULL;
    print_name(file);
    printf("\n");

    sprintf(label, "read-%s", name);
    if (FAILED(hr = query(file, &IID_IRandomAccessStreamReference, &reference)))
    {
        printf("%s hr=0x%08lx\n", label, (unsigned long)hr);
        return file;
    }
    hr = SLOT(reference, 6, GET_OBJECT_FN)(reference, &operation);
    if (!(stream = result_of(label, hr, operation, 6, 8))) goto done;
    if (SUCCEEDED(query(stream, &IID_IContentTypeProvider, &provider)))
        SLOT(provider, 6, GET_HSTRING_FN)(provider, &content_type);
    printf(" content-type=%s", text(content_type));
    if (SUCCEEDED(hr = query(stream, &IID_IRandomAccessStream, &random))
            && SUCCEEDED(hr = SLOT(decoder_statics, 14, OBJECT_OBJECT_FN)(decoder_statics, random, &operation)))
    {
        HRESULT error = S_OK;
        int status = wait_for(operation, 6, &error);

        if (status == 1) hr = SLOT(operation, 8, GET_OBJECT_FN)(operation, &decoder);
        else hr = status < 0 ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : error;
        release(operation);
    }
    if (SUCCEEDED(hr) && decoder && SUCCEEDED(hr = query(decoder, &IID_IBitmapFrame, &frame)))
    {
        SLOT(frame, 9, GET_INT32_FN)(frame, &alpha);
        SLOT(frame, 12, GET_UINT32_FN)(frame, &width);
        SLOT(frame, 13, GET_UINT32_FN)(frame, &height);
        if (SUCCEEDED(hr = SLOT(frame, 16, GET_OBJECT_FN)(frame, &operation)))
        {
            HRESULT error = S_OK;
            int status = wait_for(operation, 6, &error);

            if (status == 1) hr = SLOT(operation, 8, GET_OBJECT_FN)(operation, &pixels);
            else hr = status < 0 ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : error;
            release(operation);
        }
        if (SUCCEEDED(hr) && pixels) hr = SLOT(pixels, 6, DETACH_FN)(pixels, &size, &data);
    }
    printf(" decode-hr=0x%08lx size=%ux%u alpha=%d", (unsigned long)hr, width, height, alpha);
    if (SUCCEEDED(hr) && data && size == width * height * 4)
        print_pixel("centre", data, width * 4, width / 2, height / 2, FALSE);
    printf("\n");

done:
    if (data) CoTaskMemFree(data);
    pWindowsDeleteString(content_type);
    release(pixels);
    release(frame);
    release(decoder);
    release(random);
    release(provider);
    release(stream);
    release(reference);
    return file;
}

/* 6. The picture saved and read back; TRUE when every step passed. */
static BOOL save_picture(void *decoder_statics, void *decoder, const BYTE *pixels, UINT32 width, UINT32 height)
{
    void *folder_statics = NULL, *temp = NULL, *folder = NULL, *encoder_statics = NULL, *stream = NULL, *encoder = NULL;
    void *transform = NULL, *jpeg = NULL, *png = NULL, *copy = NULL, *item = NULL, *operation = NULL, *action = NULL;
    void *gone = NULL;
    WCHAR temp_path[MAX_PATH];
    HSTRING path, name;
    BOOL passed = FALSE;
    GUID png_id;
    HRESULT hr;

    path = string(L"Windows.Storage.StorageFolder");
    hr = pRoGetActivationFactory(path, &IID_IStorageFolderStatics, &folder_statics);
    pWindowsDeleteString(path);
    printf("storage-folder-statics hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;

    /* IStorageFolderStatics: GetFolderFromPathAsync is slot 6. The temporary folder, as Windows names it, ends with a
     * separator. */
    GetTempPathW(MAX_PATH, temp_path);
    path = string(temp_path);
    hr = SLOT(folder_statics, 6, HSTRING_OBJECT_FN)(folder_statics, path, &operation);
    pWindowsDeleteString(path);
    if (!(temp = result_of("get-folder", hr, operation, 6, 8))) goto done;
    printf("\n");

    /* IStorageFolder: CreateFolderAsync is slot 9. */
    name = string(L"videoprobe");
    hr = SLOT(temp, 9, HSTRING_INT32_OBJECT_FN)(temp, name, 1 /* ReplaceExisting */, &operation);
    pWindowsDeleteString(name);
    if (!(folder = result_of("create-folder", hr, operation, 6, 8))) goto done;
    print_name(folder);
    printf("\n");

    name = string(L"Windows.Graphics.Imaging.BitmapEncoder");
    hr = pRoGetActivationFactory(name, &IID_IBitmapEncoderStatics, &encoder_statics);
    pWindowsDeleteString(name);
    printf("bitmap-encoder-statics hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;

    /* The JPEG, transcoded from the decoder. IBitmapEncoderStatics: CreateForTranscodingAsync is slot 15. */
    if (!(stream = create_and_open(folder, L"picture.jpg", "jpeg"))) goto done;
    printf("\n");
    hr = SLOT(encoder_statics, 15, OBJECT_OBJECT_OBJECT_FN)(encoder_statics, stream, decoder, &operation);
    if (!(encoder = result_of("transcode", hr, operation, 6, 8))) goto done;
    printf("\n");
    if (!flush_encoder(encoder, stream, "jpeg")) goto done;
    release(encoder);
    encoder = NULL;
    release(stream);
    stream = NULL;

    /* The PNG, from the pixels, at half the size. IBitmapEncoderStatics: PngEncoderId is slot 8, CreateAsync 13;
     * IBitmapEncoder: BitmapTransform 15, SetPixelData 16; IBitmapTransform: put_ScaledWidth 7, put_ScaledHeight 9. */
    if (!(stream = create_and_open(folder, L"picture.png", "png"))) goto done;
    printf("\n");
    SLOT(encoder_statics, 8, GET_GUID_FN)(encoder_statics, &png_id);
    hr = SLOT(encoder_statics, 13, GUID_OBJECT_OBJECT_FN)(encoder_statics, png_id, stream, &operation);
    if (!(encoder = result_of("create-encoder", hr, operation, 6, 8))) goto done;
    if (SUCCEEDED(hr = SLOT(encoder, 15, GET_OBJECT_FN)(encoder, &transform))
            && SUCCEEDED(hr = SLOT(transform, 7, PUT_UINT32_FN)(transform, width / 2))
            && SUCCEEDED(hr = SLOT(transform, 9, PUT_UINT32_FN)(transform, height / 2)))
        hr = SLOT(encoder, 16, SET_PIXEL_DATA_FN)(encoder, 87 /* Bgra8 */, 1 /* Straight */, width, height, 96.0, 96.0,
                width * height * 4, pixels);
    printf(" set-pixel-data-hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr) || !flush_encoder(encoder, stream, "png")) goto done;

    /* Each read back. */
    if (!(jpeg = read_back(decoder_statics, folder, L"picture.jpg", "jpeg"))) goto done;
    if (!(png = read_back(decoder_statics, folder, L"picture.png", "png"))) goto done;

    /* A copy, renamed. IStorageFile: CopyAsync with a name and an option is slot 12; IStorageItem: RenameAsync 7. */
    name = string(L"copy.jpg");
    hr = SLOT(jpeg, 12, OBJECT_HSTRING_INT32_OBJECT_FN)(jpeg, folder, name, 2 /* FailIfExists */, &operation);
    pWindowsDeleteString(name);
    if (!(copy = result_of("copy", hr, operation, 6, 8))) goto done;
    print_name(copy);
    printf("\n");
    if (FAILED(hr = query(copy, &IID_IStorageItem, &item))) goto done;
    name = string(L"renamed.jpg");
    hr = SLOT(item, 7, HSTRING_INT32_OBJECT_FN)(item, name, 2 /* FailIfExists */, &action);
    pWindowsDeleteString(name);
    hr = action_result("rename", hr, action);
    print_name(copy);
    printf("\n");
    if (FAILED(hr)) goto done;
    release(item);
    item = NULL;

    /* The folder deleted, then looked for. IStorageItem: DeleteAsync with an option is slot 9; IStorageFolder:
     * GetFolderAsync 11. */
    if (FAILED(hr = query(folder, &IID_IStorageItem, &item))) goto done;
    hr = SLOT(item, 9, INT32_OBJECT_FN)(item, 1 /* PermanentDelete */, &action);
    hr = action_result("delete", hr, action);
    printf("\n");
    if (FAILED(hr)) goto done;
    name = string(L"videoprobe");
    hr = SLOT(temp, 11, HSTRING_OBJECT_FN)(temp, name, &operation);
    pWindowsDeleteString(name);
    if ((gone = result_of("gone", hr, operation, 6, 8)))
    {
        printf("\n");
        goto done;
    }
    passed = TRUE;

done:
    release(gone);
    release(item);
    release(copy);
    release(png);
    release(jpeg);
    release(transform);
    release(encoder);
    release(stream);
    release(encoder_statics);
    release(folder);
    release(temp);
    release(folder_statics);
    return passed;
}

/* 5. The picture decoded as LINE asks next; TRUE when every step passed. */
static BOOL decode_thumbnail(void *thumbnail)
{
    void *statics = NULL, *stream = NULL, *operation = NULL, *decoder = NULL, *frame = NULL, *other = NULL;
    void *pixels = NULL, *object = NULL, *transform = NULL, *with_bitmap = NULL, *bitmap = NULL, *buffer = NULL;
    void *memory = NULL, *reference = NULL, *access = NULL, *foreign = NULL;
    UINT32 frames = 0, width = 0, height = 0, other_width = 0, other_height = 0, turned_width, turned_height;
    UINT32 size = 0, capacity = 0;
    INT32 format = 0, alpha = 0, bitmap_width = 0, bitmap_height = 0;
    struct plane plane = {0};
    struct wrapper *wrapper;
    double dpi_x = 0, dpi_y = 0;
    BOOL passed = FALSE;
    HSTRING class_id;
    BYTE *data = NULL, *kept = NULL;
    HRESULT hr;

    class_id = string(L"Windows.Graphics.Imaging.BitmapDecoder");
    hr = pRoGetActivationFactory(class_id, &IID_IBitmapDecoderStatics, &statics);
    pWindowsDeleteString(class_id);
    printf("bitmap-decoder-statics hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;

    /* The stream as LINE has it, at its start; the probe has read it to its end. */
    if (FAILED(hr = query(thumbnail, &IID_IRandomAccessStream, &stream))
            || FAILED(hr = SLOT(stream, 11, PUT_UINT64_FN)(stream, 0)))
    {
        printf("decoder-stream hr=0x%08lx\n", (unsigned long)hr);
        goto done;
    }
    /* IBitmapDecoderStatics: CreateAsync is slot 14; IBitmapDecoder: FrameCount 8, GetFrameAsync 10. */
    hr = SLOT(statics, 14, OBJECT_OBJECT_FN)(statics, stream, &operation);
    if (!(decoder = result_of("create-decoder", hr, operation, 6, 8))) goto done;
    SLOT(decoder, 8, GET_UINT32_FN)(decoder, &frames);
    /* IBitmapFrame: BitmapPixelFormat 8, BitmapAlphaMode 9, DpiX 10, DpiY 11, PixelWidth 12, PixelHeight 13. */
    if (SUCCEEDED(hr = query(decoder, &IID_IBitmapFrame, &frame)))
    {
        SLOT(frame, 8, GET_INT32_FN)(frame, &format);
        SLOT(frame, 9, GET_INT32_FN)(frame, &alpha);
        SLOT(frame, 10, GET_DOUBLE_FN)(frame, &dpi_x);
        SLOT(frame, 11, GET_DOUBLE_FN)(frame, &dpi_y);
    }
    printf(" frames=%u format=%d alpha=%d dpi=%.0fx%.0f", frames, format, alpha, dpi_x, dpi_y);
    if (FAILED(hr) || !frame_size(decoder, &width, &height)) goto done;

    /* A BitmapFrame's default interface is IBitmapFrame: its size is read through what the operation gave. */
    hr = SLOT(decoder, 10, UINT32_OBJECT_FN)(decoder, 0, &operation);
    if (!(other = result_of("get-frame", hr, operation, 6, 8))) goto done;
    if (SUCCEEDED(hr = SLOT(other, 12, GET_UINT32_FN)(other, &other_width)))
        hr = SLOT(other, 13, GET_UINT32_FN)(other, &other_height);
    printf(" size-hr=0x%08lx size=%ux%u\n", (unsigned long)hr, other_width, other_height);
    if (FAILED(hr) || other_width != width || other_height != height) goto done;

    /* GetPixelDataAsync is slot 16; IPixelDataProvider: DetachPixelData 6. */
    hr = SLOT(frame, 16, GET_OBJECT_FN)(frame, &operation);
    if (!(pixels = result_of("pixel-data", hr, operation, 6, 8))) goto done;
    hr = SLOT(pixels, 6, DETACH_FN)(pixels, &size, &data);
    printf(" detach-hr=0x%08lx bytes=%u", (unsigned long)hr, size);
    if (FAILED(hr) || size != width * height * 4)
    {
        printf("\n");
        goto done;
    }
    print_pixel("centre", data, width * 4, width / 2, height / 2, FALSE);
    print_pixel("top", data, width * 4, width / 2, height / 16, FALSE);
    print_pixel("corner", data, width * 4, 0, 0, FALSE);
    printf("\n");
    /* Kept for the PNG of step 6. */
    kept = data;
    data = NULL;
    release(pixels);
    pixels = NULL;

    /* Half the size, turned a quarter clockwise, R G B A with premultiplied alpha. IBitmapTransform: put_ScaledWidth
     * is slot 7, put_ScaledHeight 9, put_Rotation 15; GetPixelDataTransformedAsync is the frame's slot 17. */
    class_id = string(L"Windows.Graphics.Imaging.BitmapTransform");
    if (SUCCEEDED(hr = pRoActivateInstance(class_id, &object)))
        hr = query(object, &IID_IBitmapTransform, &transform);
    pWindowsDeleteString(class_id);
    if (SUCCEEDED(hr)) hr = SLOT(transform, 7, PUT_UINT32_FN)(transform, width / 2);
    if (SUCCEEDED(hr)) hr = SLOT(transform, 9, PUT_UINT32_FN)(transform, height / 2);
    if (SUCCEEDED(hr)) hr = SLOT(transform, 15, PUT_UINT32_FN)(transform, 1 /* Clockwise90Degrees */);
    printf("bitmap-transform hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;
    hr = SLOT(frame, 17, TRANSFORMED_FN)(frame, 30 /* Rgba8 */, 0 /* Premultiplied */, transform,
            0 /* IgnoreExifOrientation */, 0 /* DoNotColorManage */, &operation);
    if (!(pixels = result_of("transformed", hr, operation, 6, 8))) goto done;
    turned_width = height / 2;
    turned_height = width / 2;
    hr = SLOT(pixels, 6, DETACH_FN)(pixels, &size, &data);
    printf(" detach-hr=0x%08lx bytes=%u size=%ux%u", (unsigned long)hr, size, turned_width, turned_height);
    if (FAILED(hr) || size != turned_width * turned_height * 4)
    {
        printf("\n");
        goto done;
    }
    /* The picture's top is now at its right. */
    print_pixel("centre", data, turned_width * 4, turned_width / 2, turned_height / 2, TRUE);
    print_pixel("right", data, turned_width * 4, turned_width - 1 - turned_width / 16, turned_height / 2, TRUE);
    print_pixel("corner", data, turned_width * 4, 0, 0, TRUE);
    printf("\n");
    CoTaskMemFree(data);
    data = NULL;

    /* IBitmapFrameWithSoftwareBitmap: GetSoftwareBitmapAsync is slot 6. ISoftwareBitmap: BitmapPixelFormat 6,
     * BitmapAlphaMode 7, PixelWidth 8, PixelHeight 9, LockBuffer 15. IBitmapBuffer: GetPlaneDescription 7.
     * IMemoryBuffer: CreateReference 6. IMemoryBufferByteAccess: GetBuffer 3. */
    if (FAILED(hr = query(decoder, &IID_IBitmapFrameWithSoftwareBitmap, &with_bitmap)))
    {
        printf("software-bitmap hr=0x%08lx\n", (unsigned long)hr);
        goto done;
    }
    hr = SLOT(with_bitmap, 6, GET_OBJECT_FN)(with_bitmap, &operation);
    if (!(bitmap = result_of("software-bitmap", hr, operation, 6, 8))) goto done;
    SLOT(bitmap, 6, GET_INT32_FN)(bitmap, &format);
    SLOT(bitmap, 7, GET_INT32_FN)(bitmap, &alpha);
    SLOT(bitmap, 8, GET_INT32_FN)(bitmap, &bitmap_width);
    SLOT(bitmap, 9, GET_INT32_FN)(bitmap, &bitmap_height);
    printf(" size=%dx%d format=%d alpha=%d", bitmap_width, bitmap_height, format, alpha);
    if (SUCCEEDED(hr = SLOT(bitmap, 15, INT32_OBJECT_FN)(bitmap, 0 /* Read */, &buffer))
            && SUCCEEDED(hr = SLOT(buffer, 7, INT32_OBJECT_FN)(buffer, 0, (void **)&plane))
            && SUCCEEDED(hr = query(buffer, &IID_IMemoryBuffer, &memory))
            && SUCCEEDED(hr = SLOT(memory, 6, GET_OBJECT_FN)(memory, &reference))
            && SUCCEEDED(hr = query(reference, &IID_IMemoryBufferByteAccess, &access)))
        hr = SLOT(access, 3, GET_BUFFER_FN)(access, &data, &capacity);
    printf(" buffer-hr=0x%08lx plane=%dx%d stride=%d capacity=%u", (unsigned long)hr, plane.width, plane.height,
           plane.stride, capacity);
    if (FAILED(hr) || !data || plane.width != bitmap_width || plane.height != bitmap_height
            || capacity < (UINT32)plane.stride * plane.height)
    {
        printf("\n");
        data = NULL;
        goto done;
    }
    print_pixel("centre", data + plane.start, plane.stride, plane.width / 2, plane.height / 2, FALSE);
    printf("\n");
    data = NULL;

    /* The same picture through another library's stream. */
    wrapper = malloc(sizeof(*wrapper));
    wrapper->vtbl = wrapper_vtbl;
    wrapper->ref = 1;
    wrapper->inner = stream;
    add_ref(stream);
    hr = SLOT(statics, 14, OBJECT_OBJECT_FN)(statics, wrapper, &operation);
    release(wrapper);
    if (!(foreign = result_of("foreign-stream", hr, operation, 6, 8))) goto done;
    if (!frame_size(foreign, &other_width, &other_height)) goto done;

    /* 6. The picture saved. */
    if (!save_picture(statics, decoder, kept, width, height)) goto done;
    passed = TRUE;

done:
    if (kept) CoTaskMemFree(kept);
    if (data) CoTaskMemFree(data);
    release(foreign);
    release(access);
    release(reference);
    release(memory);
    release(buffer);
    release(bitmap);
    release(with_bitmap);
    release(transform);
    release(object);
    release(pixels);
    release(other);
    release(frame);
    release(decoder);
    release(stream);
    release(statics);
    return passed;
}

/* A progress handler of an IAsyncActionWithProgress<double>: IUnknown, then Invoke( action, progress ). It counts the
 * reports and keeps the last. */
struct progress_handler
{
    void *vtbl;
    LONG ref;
    LONG reports;
    double last;
};

static HRESULT WINAPI progress_handler_QueryInterface(struct progress_handler *iface, REFIID iid, void **out)
{
    if (IsEqualGUID(iid, &IID_IAsyncInfo))
    {
        *out = NULL;
        return E_NOINTERFACE;
    }
    InterlockedIncrement(&iface->ref);
    *out = iface;
    return S_OK;
}

static ULONG WINAPI progress_handler_AddRef(struct progress_handler *iface)
{
    return InterlockedIncrement(&iface->ref);
}

static ULONG WINAPI progress_handler_Release(struct progress_handler *iface)
{
    ULONG ref = InterlockedDecrement(&iface->ref);
    if (!ref) free(iface);
    return ref;
}

static HRESULT WINAPI progress_handler_Invoke(struct progress_handler *iface, void *action, double progress)
{
    InterlockedIncrement(&iface->reports);
    iface->last = progress;
    return S_OK;
}

static void *progress_handler_vtbl[] =
{
    progress_handler_QueryInterface, progress_handler_AddRef, progress_handler_Release, progress_handler_Invoke
};

/* A profile's video and audio, as ` container=... video=H264 WxH frame-rate=N/D bitrate=B audio=AAC R Hz C channels`
 * printed. IMediaEncodingProfile: Video is slot 9, Audio 7, Container 11; IVideoEncodingProperties: Bitrate 7, Width
 * 9, Height 11, FrameRate 12; IMediaEncodingProperties: Subtype 9; IMediaRatio: Numerator 7, Denominator 9;
 * IAudioEncodingProperties: ChannelCount 9, SampleRate 11. */
static void print_profile(void *profile)
{
    void *video = NULL, *audio = NULL, *container = NULL, *properties = NULL, *ratio = NULL;
    UINT32 width = 0, height = 0, bitrate = 0, numerator = 0, denominator = 0, rate = 0, channels = 0;
    HSTRING subtype = NULL;

    if (SUCCEEDED(SLOT(profile, 11, GET_OBJECT_FN)(profile, &container)) && container
            && SUCCEEDED(query(container, &IID_IMediaEncodingProperties, &properties)))
        SLOT(properties, 9, GET_HSTRING_FN)(properties, &subtype);
    printf(" container=%s", text(subtype));
    pWindowsDeleteString(subtype);
    subtype = NULL;
    release(properties);
    properties = NULL;
    if (SUCCEEDED(SLOT(profile, 9, GET_OBJECT_FN)(profile, &video)) && video)
    {
        if (SUCCEEDED(query(video, &IID_IMediaEncodingProperties, &properties)))
            SLOT(properties, 9, GET_HSTRING_FN)(properties, &subtype);
        SLOT(video, 7, GET_UINT32_FN)(video, &bitrate);
        SLOT(video, 9, GET_UINT32_FN)(video, &width);
        SLOT(video, 11, GET_UINT32_FN)(video, &height);
        if (SUCCEEDED(SLOT(video, 12, GET_OBJECT_FN)(video, &ratio)) && ratio)
        {
            SLOT(ratio, 7, GET_UINT32_FN)(ratio, &numerator);
            SLOT(ratio, 9, GET_UINT32_FN)(ratio, &denominator);
        }
        printf(" video=%s size=%ux%u frame-rate=%u/%u bitrate=%u", text(subtype), width, height, numerator, denominator,
               bitrate);
    }
    else printf(" video=none");
    pWindowsDeleteString(subtype);
    subtype = NULL;
    release(properties);
    properties = NULL;
    if (SUCCEEDED(SLOT(profile, 7, GET_OBJECT_FN)(profile, &audio)) && audio)
    {
        if (SUCCEEDED(query(audio, &IID_IMediaEncodingProperties, &properties)))
            SLOT(properties, 9, GET_HSTRING_FN)(properties, &subtype);
        SLOT(audio, 9, GET_UINT32_FN)(audio, &channels);
        SLOT(audio, 11, GET_UINT32_FN)(audio, &rate);
        printf(" audio=%s rate=%u channels=%u", text(subtype), rate, channels);
    }
    else printf(" audio=none");
    pWindowsDeleteString(subtype);
    release(properties);
    release(ratio);
    release(audio);
    release(video);
    release(container);
}

/* The profile MediaEncodingProfile's CreateFromFileAsync reads of a file, as a `NAME` line.
 * IMediaEncodingProfileStatics: CreateFromFileAsync is slot 11. */
static BOOL profile_of_file(void *profile_statics, void *file, const char *name)
{
    void *operation = NULL, *profile;
    HRESULT hr;

    hr = SLOT(profile_statics, 11, OBJECT_OBJECT_FN)(profile_statics, file, &operation);
    if (!(profile = result_of(name, hr, operation, 6, 8))) return FALSE;
    print_profile(profile);
    printf("\n");
    release(profile);
    return TRUE;
}

/* 7. The clip transcoded and read back; TRUE when every step passed. */
static BOOL transcode_clip(void *source, void *clip_statics)
{
    void *api_statics = NULL, *profile_statics = NULL, *profile = NULL, *video = NULL, *folder_statics = NULL;
    void *temp = NULL, *folder = NULL, *destination = NULL, *object = NULL, *transcoder = NULL, *operation = NULL;
    void *result = NULL, *action = NULL, *item = NULL, *clip = NULL;
    struct progress_handler *progress = NULL;
    WCHAR temp_path[MAX_PATH];
    HSTRING class_id, type, method;
    BYTE present = 0, can_transcode = 0;
    INT32 failure = -1;
    INT64 duration = 0;
    BOOL passed = FALSE;
    HRESULT hr;

    /* IApiInformationStatics: IsMethodPresent is slot 7. */
    class_id = string(L"Windows.Foundation.Metadata.ApiInformation");
    if (SUCCEEDED(hr = pRoGetActivationFactory(class_id, &IID_IApiInformationStatics, &api_statics)))
    {
        type = string(L"Windows.Media.MediaProperties.MediaEncodingProfile");
        method = string(L"CreateMp4");
        hr = SLOT(api_statics, 7, HSTRING_HSTRING_BYTE_FN)(api_statics, type, method, &present);
        pWindowsDeleteString(method);
        pWindowsDeleteString(type);
    }
    pWindowsDeleteString(class_id);
    printf("api-information hr=0x%08lx create-mp4=%u\n", (unsigned long)hr, present);
    if (FAILED(hr) || !present) goto done;

    class_id = string(L"Windows.Media.MediaProperties.MediaEncodingProfile");
    hr = pRoGetActivationFactory(class_id, &IID_IMediaEncodingProfileStatics, &profile_statics);
    pWindowsDeleteString(class_id);
    printf("encoding-profile-statics hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;
    if (!profile_of_file(profile_statics, source, "profile-of-clip")) goto done;

    /* Vga, set as LINE sets Wvga's: the video's size, here half the clip's 360 by 640, upright, its bitrate and 24
     * frames a second; the sound's bitrate and one channel. IMediaEncodingProfileStatics: CreateMp4 is slot 9;
     * IMediaEncodingProfile: Audio 7, Video 9; IVideoEncodingProperties: put_Bitrate 6, put_Width 8, put_Height 10,
     * FrameRate 12; IMediaRatio: put_Numerator 6, put_Denominator 8; IAudioEncodingProperties: put_Bitrate 6,
     * put_ChannelCount 8. */
    hr = SLOT(profile_statics, 9, INT32_OBJECT_FN)(profile_statics, 6 /* Vga */, &profile);
    if (SUCCEEDED(hr) && SUCCEEDED(hr = SLOT(profile, 9, GET_OBJECT_FN)(profile, &video)) && video)
    {
        void *ratio = NULL, *audio = NULL;

        SLOT(video, 8, PUT_UINT32_FN)(video, 180);
        SLOT(video, 10, PUT_UINT32_FN)(video, 320);
        SLOT(video, 6, PUT_UINT32_FN)(video, 300000);
        if (SUCCEEDED(SLOT(video, 12, GET_OBJECT_FN)(video, &ratio)) && ratio)
        {
            SLOT(ratio, 6, PUT_UINT32_FN)(ratio, 24);
            SLOT(ratio, 8, PUT_UINT32_FN)(ratio, 1);
            release(ratio);
        }
        if (SUCCEEDED(SLOT(profile, 7, GET_OBJECT_FN)(profile, &audio)) && audio)
        {
            SLOT(audio, 6, PUT_UINT32_FN)(audio, 96000);
            SLOT(audio, 8, PUT_UINT32_FN)(audio, 1);
            release(audio);
        }
    }
    printf("create-mp4 hr=0x%08lx", (unsigned long)hr);
    if (FAILED(hr) || !video)
    {
        printf("\n");
        goto done;
    }
    print_profile(profile);
    printf("\n");

    /* The destination: a file of a folder of its own in the temporary folder. */
    class_id = string(L"Windows.Storage.StorageFolder");
    hr = pRoGetActivationFactory(class_id, &IID_IStorageFolderStatics, &folder_statics);
    pWindowsDeleteString(class_id);
    if (FAILED(hr)) goto done;
    GetTempPathW(MAX_PATH, temp_path);
    class_id = string(temp_path);
    hr = SLOT(folder_statics, 6, HSTRING_OBJECT_FN)(folder_statics, class_id, &operation);
    pWindowsDeleteString(class_id);
    if (!(temp = result_of("mp4-temp", hr, operation, 6, 8))) goto done;
    printf("\n");
    class_id = string(L"videoprobe-transcode");
    hr = SLOT(temp, 9, HSTRING_INT32_OBJECT_FN)(temp, class_id, 1 /* ReplaceExisting */, &operation);
    pWindowsDeleteString(class_id);
    if (!(folder = result_of("mp4-folder", hr, operation, 6, 8))) goto done;
    printf("\n");
    class_id = string(L"transcoded.mp4");
    hr = SLOT(folder, 7, HSTRING_INT32_OBJECT_FN)(folder, class_id, 1 /* ReplaceExisting */, &operation);
    pWindowsDeleteString(class_id);
    if (!(destination = result_of("mp4-file", hr, operation, 6, 8))) goto done;
    print_name(destination);
    printf("\n");

    /* IMediaTranscoder: PrepareFileTranscodeAsync is slot 19; IPrepareTranscodeResult: CanTranscode 6, FailureReason 7,
     * TranscodeAsync 8; IAsyncActionWithProgress<double>: put_Progress 6, put_Completed 8, GetResults 10. */
    class_id = string(L"Windows.Media.Transcoding.MediaTranscoder");
    if (SUCCEEDED(hr = pRoActivateInstance(class_id, &object)))
        hr = query(object, &IID_IMediaTranscoder, &transcoder);
    pWindowsDeleteString(class_id);
    printf("media-transcoder hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;
    hr = SLOT(transcoder, 19, OBJECT_OBJECT_OBJECT_OBJECT_FN)(transcoder, source, destination, profile, &operation);
    if (!(result = result_of("prepare-transcode", hr, operation, 6, 8))) goto done;
    SLOT(result, 6, GET_BYTE_FN)(result, &can_transcode);
    SLOT(result, 7, GET_INT32_FN)(result, &failure);
    printf(" can-transcode=%u failure=%d\n", can_transcode, failure);
    if (!can_transcode) goto done;

    progress = malloc(sizeof(*progress));
    progress->vtbl = progress_handler_vtbl;
    progress->ref = 1;
    progress->reports = 0;
    progress->last = -1;
    if (SUCCEEDED(hr = SLOT(result, 8, GET_OBJECT_FN)(result, &action)))
    {
        HRESULT error = S_OK;
        int status;

        SLOT(action, 6, PUT_OBJECT_FN)(action, progress);
        status = wait_for(action, 8, &error);
        if (status == 1) hr = SLOT(action, 10, VOID_FN)(action);
        else hr = status < 0 ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : error;
        printf("mp4-transcode hr=0x%08lx status=%d reports=%ld last=%.0f\n", (unsigned long)hr, status,
               progress->reports, progress->last);
    }
    else printf("mp4-transcode hr=0x%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto done;

    /* The result read back: its profile, and its duration through MediaClip. IMediaClipStatics: CreateFromFileAsync is
     * slot 7; IMediaClip: OriginalDuration 10. */
    if (!profile_of_file(profile_statics, destination, "profile-of-result")) goto done;
    hr = SLOT(clip_statics, 7, OBJECT_OBJECT_FN)(clip_statics, destination, &operation);
    if (!(clip = result_of("result-clip", hr, operation, 6, 8))) goto done;
    SLOT(clip, 10, GET_INT64_FN)(clip, &duration);
    printf(" duration=%lld\n", (long long)duration);

    /* A copy of the result where the test asks for one (VIDEOPROBE_KEEP), for it to hear the sound: what a partner
     * receives, as LINE sends the file it made. */
    {
        WCHAR keep[MAX_PATH], made[MAX_PATH + 40];

        if (GetEnvironmentVariableW(L"VIDEOPROBE_KEEP", keep, MAX_PATH))
        {
            wcscpy(made, temp_path);
            wcscat(made, L"videoprobe-transcode\\transcoded.mp4");
            printf("mp4-kept copied=%d\n", CopyFileW(made, keep, FALSE) ? 1 : 0);
        }
    }

    /* The folder deleted. */
    if (SUCCEEDED(hr = query(folder, &IID_IStorageItem, &item)))
    {
        hr = SLOT(item, 9, INT32_OBJECT_FN)(item, 1 /* PermanentDelete */, &action);
        hr = action_result("mp4-delete", hr, action);
        action = NULL;
        printf("\n");
    }
    passed = SUCCEEDED(hr);

done:
    if (progress) progress_handler_Release(progress);
    release(clip);
    release(item);
    release(action);
    release(result);
    release(transcoder);
    release(object);
    release(destination);
    release(folder);
    release(temp);
    release(folder_statics);
    release(video);
    release(profile);
    release(profile_statics);
    release(api_statics);
    return passed;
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

    /* 5. The picture decoded, 6. saved, and 7. the clip transcoded. */
    if (decode_thumbnail(thumbnail) && transcode_clip(file, clip_statics)) printf("done\n");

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
