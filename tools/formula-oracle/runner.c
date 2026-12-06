/*
 * Runs formula cases through the original WDIGT3UTIL.dll and records what it
 * returns, so the Rust evaluator can be compared with it.
 *
 *   runner.exe <WDIGT3UTIL.dll> <cases.tsv> <results.tsv>
 *
 * Build (32-bit, the DLL is x86): i686-w64-mingw32-gcc -O2 -o runner.exe runner.c
 *
 * cases.tsv:   kind \t type \t text \t buffer_hex \t decimals
 * results.tsv: the same five fields, then: ret \t output \t dll_error_text
 *
 * The DLL is loaded afresh for every case because it keeps state in globals
 * (a fncheck that sees '-' leaves a sign flag set for later calls). A case
 * that crashes the DLL is recorded as CRASH and the run continues in a new
 * child process.
 */
#include <windows.h>
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef int(__cdecl *fnparse_t)(char *s, unsigned char *buf, int decimals);
typedef int(__cdecl *fncheck_t)(const char *formula, const char *cond, unsigned char *buf);

#define IMAGE_BASE 0x10000000u
#define ERR_TEXT_VA 0x10006698u /* DLL's global error message buffer, 516 bytes */
#define TEXT_MAX 8192
#define PAD 64

static char *read_file(const char *path, size_t *len) {
    FILE *f = fopen(path, "rb");
    if (!f) { fprintf(stderr, "cannot open %s\n", path); exit(2); }
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *buf = malloc(n + 1);
    if (fread(buf, 1, n, f) != (size_t)n) { fprintf(stderr, "read failed\n"); exit(2); }
    buf[n] = 0;
    fclose(f);
    *len = n;
    return buf;
}

static void unescape(char *s) {
    char *w = s;
    for (char *r = s; *r; r++) {
        if (*r == '\\' && r[1]) {
            r++;
            *w++ = *r == 't' ? '\t' : *r == 'n' ? '\n' : *r == 'r' ? '\r' : *r;
        } else {
            *w++ = *r;
        }
    }
    *w = 0;
}

static void write_escaped(FILE *f, const char *s) {
    for (; *s; s++) {
        switch (*s) {
        case '\\': fputs("\\\\", f); break;
        case '\t': fputs("\\t", f); break;
        case '\n': fputs("\\n", f); break;
        case '\r': fputs("\\r", f); break;
        default: fputc(*s, f);
        }
    }
}

static unsigned char *decode_hex(const char *hex, size_t *len) {
    size_t n = strlen(hex) / 2;
    unsigned char *b = calloc(n + PAD, 1);
    for (size_t i = 0; i < n; i++) {
        unsigned v;
        sscanf(hex + 2 * i, "%2x", &v);
        b[i] = (unsigned char)v;
    }
    *len = n;
    return b;
}

/* .NET String.Trim() on the ASCII range */
static char *trim(char *s) {
    while (*s && isspace((unsigned char)*s)) s++;
    char *e = s + strlen(s);
    while (e > s && isspace((unsigned char)e[-1])) *--e = 0;
    return s;
}

/* The loader rewrites ImageBase to the actual address when it relocates the DLL
 * (ASLR), so the preferred base is not checked: the error buffer is at a fixed
 * RVA of the file we analyzed. */
static int dll_error_text_available(HMODULE h) {
    IMAGE_DOS_HEADER *dos = (IMAGE_DOS_HEADER *)h;
    IMAGE_NT_HEADERS32 *nt = (IMAGE_NT_HEADERS32 *)((char *)h + dos->e_lfanew);
    return ERR_TEXT_VA - IMAGE_BASE + 516 <= nt->OptionalHeader.SizeOfImage;
}

/* Runs one case. Fills ret ("1", "0", "-1", "EXC"), out and err. */
static void run_case(const char *dll, const char *kind, const char *type, char *text,
                     const char *bufhex, int decimals, char *ret, char *out, char *err) {
    out[0] = err[0] = 0;
    HMODULE h = LoadLibraryA(dll);
    if (!h) { strcpy(ret, "LOADFAIL"); return; }
    fnparse_t fnparse = (fnparse_t)GetProcAddress(h, "fnparse");
    fncheck_t fncheck = (fncheck_t)GetProcAddress(h, "fncheck");
    if (!fnparse || !fncheck) { strcpy(ret, "NOEXPORT"); FreeLibrary(h); return; }

    size_t blen;
    unsigned char *buf = decode_hex(bufhex, &blen);
    int r;

    if (kind[0] == 'v') {
        strncpy(out, text, TEXT_MAX - 1);
        r = fnparse(out, buf, decimals);
    } else {
        /* Mirrors SDX's TestFormula: prefix the condition with "i(" or "f(",
         * split at the first '?', send "<prefix><left>)" and the text after '?'. */
        char prefixed[TEXT_MAX];
        snprintf(prefixed, sizeof prefixed, "%c(%s", type[0], text);
        char *q = strchr(prefixed, '?');
        if (!q) {
            strcpy(ret, "EXC");
            free(buf);
            FreeLibrary(h);
            return;
        }
        char left[TEXT_MAX], right[TEXT_MAX];
        size_t llen = (size_t)(q - prefixed);
        memcpy(left, prefixed, llen);
        left[llen] = 0;
        char *lt = trim(left);
        memmove(left, lt, strlen(lt) + 1);
        strcat(left, ")");
        strcpy(right, q + 1);
        char *rt = trim(right);
        memmove(right, rt, strlen(rt) + 1);
        r = fncheck(left, right, buf);
    }

    sprintf(ret, "%d", r);
    if (dll_error_text_available(h)) {
        strncpy(err, (char *)h + (ERR_TEXT_VA - IMAGE_BASE), 515);
        err[515] = 0;
    }
    free(buf);
    FreeLibrary(h);
}

static int child(const char *dll, const char *cases_path, const char *results_path, long start) {
    size_t n;
    char *data = read_file(cases_path, &n);
    FILE *res = fopen(results_path, "ab");
    if (!res) { fprintf(stderr, "cannot open %s\n", results_path); return 2; }

    long idx = 0;
    char *p = data;
    while (*p) {
        char *eol = strchr(p, '\n');
        if (eol) *eol = 0;
        if (idx >= start && *p) {
            char *line = _strdup(p);
            char *f[5];
            int nf = 0;
            for (char *s = p; nf < 5;) {
                f[nf++] = s;
                char *t = strchr(s, '\t');
                if (!t) break;
                *t = 0;
                s = t + 1;
            }
            if (nf != 5) { fprintf(stderr, "bad line %ld\n", idx); return 2; }
            char *text = _strdup(f[2]);
            unescape(text);
            char ret[32], out[TEXT_MAX], err[516];
            run_case(dll, f[0], f[1], text, f[3], atoi(f[4]), ret, out, err);
            for (int i = 0; i < 5; i++) { fputs(f[i], res); fputc('\t', res); }
            fputs(ret, res);
            fputc('\t', res);
            write_escaped(res, out);
            fputc('\t', res);
            write_escaped(res, err);
            fputc('\n', res);
            fflush(res);
            free(text);
            free(line);
        }
        if (*p) idx++;
        if (!eol) break;
        p = eol + 1;
    }
    fclose(res);
    return 0;
}

static long count_lines(const char *path) {
    size_t n;
    char *d = read_file(path, &n);
    long lines = 0;
    for (size_t i = 0; i < n; i++) if (d[i] == '\n') lines++;
    free(d);
    return lines;
}

static void smoke_test(const char *dll) {
    HMODULE h = LoadLibraryA(dll);
    if (!h) { fprintf(stderr, "cannot load %s (is it a 32-bit DLL next to a 32-bit runner?)\n", dll); exit(2); }
    fnparse_t fnparse = (fnparse_t)GetProcAddress(h, "fnparse");
    fncheck_t fncheck = (fncheck_t)GetProcAddress(h, "fncheck");
    if (!fnparse || !fncheck) { fprintf(stderr, "fnparse/fncheck not exported\n"); exit(2); }
    char out[TEXT_MAX] = "i(1+1)";
    unsigned char buf[PAD] = {0};
    int r = fnparse(out, buf, 0);
    int c = fncheck("i(1)", "==1", buf);
    if (r != 1 || atoi(out) != 2 || c != 1) {
        fprintf(stderr, "smoke test failed (fnparse ret=%d out='%s', fncheck ret=%d): wrong calling convention?\n", r, out, c);
        exit(2);
    }
    FreeLibrary(h);
}

int main(int argc, char **argv) {
    if (argc == 6 && strcmp(argv[1], "--child") == 0)
        return child(argv[2], argv[3], argv[4], atol(argv[5]));
    if (argc != 4) {
        fprintf(stderr, "usage: %s <WDIGT3UTIL.dll> <cases.tsv> <results.tsv>\n", argv[0]);
        return 2;
    }
    const char *dll = argv[1], *cases = argv[2], *results = argv[3];
    smoke_test(dll);

    long total = count_lines(cases);
    fclose(fopen(results, "wb"));
    long start = 0, crashes = 0;
    while (start < total) {
        char cmd[2048];
        snprintf(cmd, sizeof cmd, "\"%s\" --child \"%s\" \"%s\" \"%s\" %ld", argv[0], dll, cases, results, start);
        STARTUPINFOA si = {sizeof si};
        PROCESS_INFORMATION pi;
        if (!CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            fprintf(stderr, "cannot start child\n");
            return 2;
        }
        WaitForSingleObject(pi.hProcess, INFINITE);
        DWORD code;
        GetExitCodeProcess(pi.hProcess, &code);
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
        long done = count_lines(results);
        if (code == 0) break;
        if (code == 2) { fprintf(stderr, "child failed; stopping\n"); return 2; }

        /* The case at index `done` crashed the DLL: record it and continue after it. */
        size_t n;
        char *data = read_file(cases, &n);
        char *p = data;
        for (long i = 0; i < done; i++) p = strchr(p, '\n') + 1;
        char *eol = strchr(p, '\n');
        if (eol) *eol = 0;
        FILE *res = fopen(results, "ab");
        fprintf(res, "%s\tCRASH\t\t\n", p);
        fclose(res);
        free(data);
        crashes++;
        start = done + 1;
        fprintf(stderr, "case %ld crashed the DLL (exit 0x%lx)\n", done, (unsigned long)code);
    }
    fprintf(stderr, "done: %ld cases, %ld crashes\n", count_lines(results), crashes);
    return 0;
}
