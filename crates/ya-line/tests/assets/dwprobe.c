/*
 * dwprobe: what DirectWrite's colour glyph run enumerator gives before the first MoveNext, field by
 * field, and the image format of every run (ya-line's ticket 50). ya-line's own test program, run on
 * Windows 11 to learn what it answers and under ya-line's Runtime by crates/ya-line/tests/runtime_pinned.rs;
 * not Wine code.
 *
 *   dwprobe --family NAME CASE   a face of an installed family (Segoe UI Emoji on Windows)
 *   dwprobe --file PATH CASE     the face of a font file
 *
 * CASE, each run in a fresh process so that nothing is left over from an earlier enumerator:
 *   qt      U+1F600 alone, origin 0,0, advance 0, offset 0: what Qt 6.6.3 asks
 *   two     U+1F600 U+2764, origin 10,20, advances 30,40, offsets (1,2) (3,4)
 *   twonull U+1F600 U+2764, origin 10,20, no advances and no offsets (NULL)
 *   mixed   U+0023 U+1F600 (a glyph the font may not colour, then a coloured one), origin 0,0
 */
#define COBJMACROS
#include <initguid.h>
#include <windows.h>
#include <dwrite_3.h>
#include <stdio.h>
#include <string.h>

static void print_run1(const char *what, HRESULT hr, const DWRITE_COLOR_GLYPH_RUN1 *run, BOOL has_format)
{
    printf("  %-30s hr=0x%08lx", what, (unsigned long)hr);
    if (SUCCEEDED(hr) && run) {
        const DWRITE_GLYPH_RUN *g = &run->glyphRun;
        printf(" glyphs=%u", g->glyphCount);
        for (UINT32 i = 0; i < g->glyphCount && i < 4; i++)
            printf(" g%u=%u", i, g->glyphIndices ? g->glyphIndices[i] : 0);
        printf(" adv=");
        if (g->glyphAdvances)
            for (UINT32 i = 0; i < g->glyphCount && i < 4; i++)
                printf("%s%.2f", i ? "," : "", g->glyphAdvances[i]);
        else
            printf("NULL");
        printf(" off=");
        if (g->glyphOffsets)
            for (UINT32 i = 0; i < g->glyphCount && i < 4; i++)
                printf("%s(%.1f,%.1f)", i ? "," : "", g->glyphOffsets[i].advanceOffset,
                       g->glyphOffsets[i].ascenderOffset);
        else
            printf("NULL");
        printf(" origin=(%.2f,%.2f) palette=%u rgba=(%.2f,%.2f,%.2f,%.2f) em=%.1f sideways=%d bidi=%u"
               " desc=%s mode=%d face=%s",
               run->baselineOriginX, run->baselineOriginY, run->paletteIndex, run->runColor.r,
               run->runColor.g, run->runColor.b, run->runColor.a, g->fontEmSize, g->isSideways,
               g->bidiLevel, run->glyphRunDescription ? "set" : "NULL", (int)run->measuringMode,
               g->fontFace ? "set" : "NULL");
        if (has_format)
            printf(" format=0x%x", (unsigned)run->glyphImageFormat);
    }
    printf("\n");
}

static void probe(IDWriteFactory2 *f2, IDWriteFontFace *face, const char *name)
{
    UINT32 cps[2];
    UINT32 n;
    UINT16 glyphs[2] = {0};
    FLOAT advances[2] = {0};
    DWRITE_GLYPH_OFFSET offsets[2] = {{0}};
    DWRITE_GLYPH_RUN run = {0};
    FLOAT ox = 0.0f, oy = 0.0f;
    IDWriteColorGlyphRunEnumerator *e = NULL;
    IDWriteColorGlyphRunEnumerator1 *e1 = NULL;
    const DWRITE_COLOR_GLYPH_RUN1 *cr1;
    HRESULT hr;
    char what[64];

    run.fontFace = face;
    run.fontEmSize = 32.0f;
    run.glyphIndices = glyphs;
    if (!strcmp(name, "qt")) {
        cps[0] = 0x1F600; n = 1;
        run.glyphAdvances = advances;
        run.glyphOffsets = offsets;
    } else if (!strcmp(name, "two")) {
        cps[0] = 0x1F600; cps[1] = 0x2764; n = 2;
        advances[0] = 30.0f; advances[1] = 40.0f;
        offsets[0].advanceOffset = 1.0f; offsets[0].ascenderOffset = 2.0f;
        offsets[1].advanceOffset = 3.0f; offsets[1].ascenderOffset = 4.0f;
        run.glyphAdvances = advances;
        run.glyphOffsets = offsets;
        ox = 10.0f; oy = 20.0f;
    } else if (!strcmp(name, "twonull")) {
        cps[0] = 0x1F600; cps[1] = 0x2764; n = 2;
        ox = 10.0f; oy = 20.0f;
    } else if (!strcmp(name, "mixed")) {
        cps[0] = 0x0023; cps[1] = 0x1F600; n = 2;
        run.glyphAdvances = advances;
        run.glyphOffsets = offsets;
    } else {
        printf("unknown case %s\n", name);
        return;
    }
    run.glyphCount = n;
    IDWriteFontFace_GetGlyphIndices(face, cps, n, glyphs);
    printf("case %s:", name);
    for (UINT32 i = 0; i < n; i++)
        printf(" U+%04X->glyph %u", cps[i], glyphs[i]);
    printf("\n");

    hr = IDWriteFactory2_TranslateColorGlyphRun(f2, ox, oy, &run, NULL,
            DWRITE_MEASURING_MODE_GDI_CLASSIC, NULL, 0, &e);
    printf("  %-30s hr=0x%08lx\n", "TranslateColorGlyphRun", (unsigned long)hr);
    if (FAILED(hr))
        return;
    if (FAILED(IDWriteColorGlyphRunEnumerator_QueryInterface(e, &IID_IDWriteColorGlyphRunEnumerator1,
            (void **)&e1))) {
        printf("  no IDWriteColorGlyphRunEnumerator1\n");
        IDWriteColorGlyphRunEnumerator_Release(e);
        return;
    }
    /* The ...1 interface gives the image format as well; the plain one gives the same run. */
    {
        const DWRITE_COLOR_GLYPH_RUN *plain = NULL;
        HRESULT hr0 = IDWriteColorGlyphRunEnumerator_GetCurrentRun(e, &plain);
        cr1 = NULL;
        hr = IDWriteColorGlyphRunEnumerator1_GetCurrentRun(e1, &cr1);
        printf("  plain GetCurrentRun before     hr=0x%08lx same-pointer=%d\n", (unsigned long)hr0,
               plain && (const void *)plain == (const void *)cr1);
        print_run1("GetCurrentRun before MoveNext", hr, cr1, TRUE);
    }
    for (int i = 1; i <= 64; i++) {
        BOOL has = FALSE;
        hr = IDWriteColorGlyphRunEnumerator1_MoveNext(e1, &has);
        printf("  MoveNext #%-21d hr=0x%08lx has_run=%d\n", i, (unsigned long)hr, has);
        if (FAILED(hr) || !has)
            break;
        cr1 = NULL;
        hr = IDWriteColorGlyphRunEnumerator1_GetCurrentRun(e1, &cr1);
        snprintf(what, sizeof(what), "GetCurrentRun after #%d", i);
        print_run1(what, hr, cr1, TRUE);
    }
    cr1 = NULL;
    hr = IDWriteColorGlyphRunEnumerator1_GetCurrentRun(e1, &cr1);
    print_run1("GetCurrentRun at the end", hr, cr1, TRUE);
    IDWriteColorGlyphRunEnumerator1_Release(e1);
    IDWriteColorGlyphRunEnumerator_Release(e);
}

int wmain(int argc, wchar_t **argv)
{
    IDWriteFactory2 *f2 = NULL;
    IDWriteFontFace *face = NULL;
    HRESULT hr;
    char name[16];

    if (argc != 4) {
        fprintf(stderr, "usage: dwprobe --family NAME CASE | --file PATH CASE\n");
        return 2;
    }
    WideCharToMultiByte(CP_ACP, 0, argv[3], -1, name, sizeof(name), NULL, NULL);
    hr = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED, &IID_IDWriteFactory2, (IUnknown **)&f2);
    if (FAILED(hr)) {
        printf("DWriteCreateFactory hr=0x%08lx\n", (unsigned long)hr);
        return 1;
    }
    if (!wcscmp(argv[1], L"--family")) {
        IDWriteFontCollection *coll = NULL;
        IDWriteFontFamily *family = NULL;
        IDWriteFont *font = NULL;
        UINT32 index = 0;
        BOOL exists = FALSE;
        IDWriteFactory2_GetSystemFontCollection(f2, &coll, FALSE);
        IDWriteFontCollection_FindFamilyName(coll, argv[2], &index, &exists);
        if (!exists) {
            printf("family %ls missing\n", argv[2]);
            return 1;
        }
        IDWriteFontCollection_GetFontFamily(coll, index, &family);
        IDWriteFontFamily_GetFirstMatchingFont(family, DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, &font);
        hr = IDWriteFont_CreateFontFace(font, &face);
    } else {
        IDWriteFontFile *file = NULL;
        BOOL supported = FALSE;
        DWRITE_FONT_FILE_TYPE file_type;
        DWRITE_FONT_FACE_TYPE face_type = DWRITE_FONT_FACE_TYPE_TRUETYPE;
        UINT32 faces = 0;
        hr = IDWriteFactory2_CreateFontFileReference(f2, argv[2], NULL, &file);
        if (FAILED(hr)) {
            printf("CreateFontFileReference hr=0x%08lx\n", (unsigned long)hr);
            return 1;
        }
        IDWriteFontFile_Analyze(file, &supported, &file_type, &face_type, &faces);
        hr = IDWriteFactory2_CreateFontFace(f2, face_type, 1, &file, 0,
                DWRITE_FONT_SIMULATIONS_NONE, &face);
        printf("face type %d\n", (int)face_type);
    }
    if (FAILED(hr)) {
        printf("CreateFontFace hr=0x%08lx\n", (unsigned long)hr);
        return 1;
    }
    probe(f2, face, name);
    fflush(stdout);
    return 0;
}
