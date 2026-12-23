// probe.c -- Jmail NAPI symbol-scope forensics probe (pure C, x64 emulator line).
//
// Purpose (BUG-REPORT-emulator-napi-namespace follow-up): run an in-process
// T0-T4 dlsym/dlopen evidence chain inside libjmail_core_ohos.so itself, so
// no hdc-side /proc read permission is needed (uid 2000 cannot read the app
// process maps from shell; the process can always read /proc/self/maps).
//
// Rounds (both mandatory, 项目负责人 probe line):
//   ROUND1: __attribute__((constructor)) -- fires while the ArkTS runtime
//           dlopens this .so; ace_napi may not be fully loaded yet (timing).
//   ROUND2: exported napi_jprobe_run() -- invoked from EntryAbility
//           onWindowStageCreate via the NAPI export "jprobeRun"; engine fully
//           initialized. Same T0-T4 logic, tagged ROUND2.
//
// Steps per round:
//   T0  /proc/self/maps scan -- lines matching ace_napi / libjmail /
//       platformsdk logged verbatim (mapping state + load paths).
//   T1  dlsym(RTLD_DEFAULT, "napi_create_promise") (+ tsfn group symbol)
//       -> pointer and full dlerror text.
//   T2  dlopen("libace_napi.z.so", RTLD_NOW | RTLD_GLOBAL) -> handle and
//       full dlerror; on failure retry absolute
//       /system/lib64/platformsdk/libace_napi.z.so (both paths recorded).
//   T3  only after a successful T2: dlsym(RTLD_DEFAULT, ...) and
//       dlsym(handle, ...) again -> pointers and full dlerror.
//   T4  machine-readable verdict:
//         PROBE_VERDICT: GLOBAL_RESTORED / NS_BLOCKED / NOT_MAPPED /
//                        LOADED_NOT_GLOBAL
//         PROBE_BRANCH:  B0_TIMING_OK / B1_NOT_MAPPED /
//                        B2_LOADED_NOT_GLOBAL / B3_NS_BLOCKED
//       Branch mapping (项目负责人 adjudication flow):
//         B0: T1 resolves directly           -> app-side timing artifact
//         B1: T0 no ace_napi mapping         -> emulator image gap
//         B2: T0 mapped + T1 fail + T2 ok    -> loaded but not global
//         B3: T0 mapped + T1 fail + T2 fail  -> namespace blocked
//
// hilog: OH_LOG_Print is resolved via dlsym at runtime (no hard UND on
// libhilog_ndk.z.so) so the probe never changes the .so load/relocation
// semantics of the baseline experiment. If OH_LOG_Print itself is outside
// the app namespace (itself a finding), raw lines are appended to
// /dev/hilog as fallback so round output is never lost.

#include <dlfcn.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <hilog/log.h>

#ifndef RTLD_DEFAULT
#define RTLD_DEFAULT ((void *)0)
#endif

#ifndef PROBE_SO_ID
#ifdef PROBE_STANDALONE
#define PROBE_SO_ID "libjmail_probe.so"
#else
#define PROBE_SO_ID "libjmail_core_ohos.so"
#endif
#endif

/* App filesDir fallback channel (bundle com.jmail.app, stage model el2). */
#define PROBE_FILE_LOG "/data/app/el2/100/base/com.jmail.app/haps/entry/files/jprobe.log"

#define PROBE_DOMAIN 0xC0DEu
#define PROBE_TAG "JPROBE"

/* OH_LOG_Print(LogType, LogLevel, unsigned domain, tag, fmt, ...) */
typedef int (*oh_log_print_fn)(int, int, unsigned int, const char *,
                               const char *, ...);

#ifdef PROBE_STANDALONE
/* Standalone probe so: OH_LOG_Print (declared by <hilog/log.h>) becomes a
 * HARD dependency on the NDK public lib libhilog_ndk.z.so (linked with
 * '-lhilog_ndk.z'). NDK public libs are resolvable in the app namespace by
 * contract, so the hilog channel cannot silently disappear the way the
 * dlsym lookup did on the emulator. The main-so build never references
 * OH_LOG_Print directly (its NEEDED set stays libc-only per the baseline
 * evidence; g_oh_log comes from dlsym there). */
#define PROBE_OH_LOG OH_LOG_Print
#else
#define PROBE_OH_LOG NULL
#endif

static oh_log_print_fn g_oh_log;
static void *g_oh_dlsym;     /* dlsym(RTLD_DEFAULT, "OH_LOG_Print") result */
static int g_hilog_fd = -1;  /* /dev/hilog raw fallback                   */
static int g_file_fd = -1;   /* app filesDir fallback                     */

static void probe_log_init(void) {
    if (g_oh_log) return;
#ifdef PROBE_STANDALONE
    g_oh_log = (oh_log_print_fn)PROBE_OH_LOG;
#endif
    dlerror();
    g_oh_dlsym = dlsym(RTLD_DEFAULT, "OH_LOG_Print");
    if (!g_oh_log) {
        g_oh_log = (oh_log_print_fn)g_oh_dlsym;
    }
    if (g_hilog_fd < 0) {
        /* also a namespace finding when the hilog API is unresolvable */
        g_hilog_fd = open("/dev/hilog", O_WRONLY | O_APPEND);
    }
    if (g_file_fd < 0) {
        g_file_fd = open(PROBE_FILE_LOG, O_WRONLY | O_APPEND | O_CREAT, 0600);
    }
}

static void probe_raw(const char *buf, size_t len) {
    if (buf && len) {
        size_t off = 0;
        while (off < len) {
            ssize_t n = write(g_hilog_fd, buf + off, len - off);
            if (n <= 0) break;
            off += (size_t)n;
        }
        ssize_t r = write(g_hilog_fd, "\n", 1);
        (void)r;
        off = 0;
        while (g_file_fd >= 0 && off < len) {
            ssize_t n = write(g_file_fd, buf + off, len - off);
            if (n <= 0) break;
            off += (size_t)n;
        }
        ssize_t r2 = write(g_file_fd, "\n", 1);
        (void)r2;
    }
}

/* JLOG: primary hilog, raw /dev/hilog + filesDir fallbacks. */
#define JLOG(...)                                                          \
    do {                                                                   \
        probe_log_init();                                                  \
        if (g_oh_log) {                                                    \
            g_oh_log(LOG_APP, LOG_INFO, PROBE_DOMAIN, PROBE_TAG,           \
                     __VA_ARGS__);                                         \
        }                                                                  \
        {                                                                  \
            char b_[512];                                                  \
            int n_ = snprintf(b_, sizeof(b_), __VA_ARGS__);                \
            if (n_ > 0) probe_raw(b_, (size_t)n_);                         \
        }                                                                  \
    } while (0)

static const char *PROBE_SYMS[] = {
    "napi_create_promise",             /* NAPI 1.x base surface (项目负责人 primary) */
    "napi_create_threadsafe_function", /* tsfn export group (shim story)    */
};
#define PROBE_SYMS_N (sizeof(PROBE_SYMS) / sizeof(PROBE_SYMS[0]))

static void probe_chomp(char *line) {
    size_t n = strlen(line);
    while (n > 0 && (line[n - 1] == '\n' || line[n - 1] == '\r'))
        line[--n] = '\0';
}

/* T0: scan /proc/self/maps for ace_napi / libjmail / platformsdk lines.
 * Returns 1 if any ace_napi mapping found, 0 if none, -1 on read failure. */
static int probe_t0_maps(const char *round) {
    int ace_mapped = 0;
    FILE *f = fopen("/proc/self/maps", "r");
    if (!f) {
        JLOG("T0[%s] fopen(/proc/self/maps) FAILED", round);
        return -1;
    }
    char line[512];
    unsigned long total = 0, n_ace = 0, n_jmail = 0, n_psd = 0;
    unsigned long n_psd_shown = 0;
    while (fgets(line, sizeof(line), f)) {
        total++;
        probe_chomp(line);
        if (strstr(line, "ace_napi")) {
            n_ace++;
            ace_mapped = 1;
            JLOG("T0[%s] MAPS[ace_napi] %{public}s", round, line);
        } else if (strstr(line, "libjmail")) {
            n_jmail++;
            JLOG("T0[%s] MAPS[libjmail] %{public}s", round, line);
        } else if (strstr(line, "platformsdk")) {
            n_psd++;
            if (n_psd_shown < 60) {
                n_psd_shown++;
                JLOG("T0[%s] MAPS[platformsdk] %{public}s", round, line);
            }
        }
    }
    fclose(f);
    JLOG("T0[%s] maps total=%{public}lu ace_napi=%{public}lu libjmail=%{public}lu platformsdk=%{public}lu(shown%{public}lu) ace_mapped=%{public}d",
         round, total, n_ace, n_jmail, n_psd, n_psd_shown, ace_mapped);
    return ace_mapped;
}

static void probe_log_dlsym_default(const char *round, const char *step,
                                    const char *name) {
    dlerror();
    void *p = dlsym(RTLD_DEFAULT, name);
    char *err = dlerror();
    if (p && !err) {
        JLOG("%s[%s] dlsym(RTLD_DEFAULT,%{public}s) OK ptr=0x%{public}lx",
             step, round, name, (unsigned long)(uintptr_t)p);
    } else {
        JLOG("%s[%s] dlsym(RTLD_DEFAULT,%{public}s) FAIL ptr=0x%{public}lx err=%{public}s",
             step, round, name, (unsigned long)(uintptr_t)p,
             err ? err : "(null)");
    }
}

/* T2: explicit global dlopen, short name first then absolute fallback. */
static void *probe_t2_dlopen(const char *round) {
    dlerror();
    void *h = dlopen("libace_napi.z.so", RTLD_NOW | RTLD_GLOBAL);
    char *err = dlerror();
    JLOG("T2[%s] dlopen(libace_napi.z.so, RTLD_NOW|RTLD_GLOBAL) handle=0x%{public}lx err=%{public}s",
         round, (unsigned long)(uintptr_t)h, err ? err : "(null)");
    if (h) return h;
    dlerror();
    void *h2 = dlopen("/system/lib64/platformsdk/libace_napi.z.so",
                      RTLD_NOW | RTLD_GLOBAL);
    char *err2 = dlerror();
    JLOG("T2[%s] dlopen(/system/lib64/platformsdk/libace_napi.z.so, RTLD_NOW|RTLD_GLOBAL) handle=0x%{public}lx err=%{public}s",
         round, (unsigned long)(uintptr_t)h2, err2 ? err2 : "(null)");
    return h2;
}

static void probe_t3(const char *round, void *handle) {
    for (unsigned i = 0; i < PROBE_SYMS_N; i++) {
        probe_log_dlsym_default(round, "T3", PROBE_SYMS[i]);
    }
    for (unsigned i = 0; i < PROBE_SYMS_N; i++) {
        dlerror();
        void *p = dlsym(handle, PROBE_SYMS[i]);
        char *err = dlerror();
        if (p && !err) {
            JLOG("T3[%s] dlsym(handle,%{public}s) OK ptr=0x%{public}lx",
                 round, PROBE_SYMS[i], (unsigned long)(uintptr_t)p);
        } else {
            JLOG("T3[%s] dlsym(handle,%{public}s) FAIL ptr=0x%{public}lx err=%{public}s",
                 round, PROBE_SYMS[i], (unsigned long)(uintptr_t)p,
                 err ? err : "(null)");
        }
    }
}

/* Full T0-T4 chain for one round. Returns verdict code:
 * 0 NOT_MAPPED, 1 LOADED_NOT_GLOBAL, 2 NS_BLOCKED, 3 GLOBAL_RESTORED(B0). */
static int probe_body(const char *round) {
    probe_log_init();
    JLOG("PROBE-ROUND[%s] begin so=%{public}s dlsym(OH_LOG_Print)=%{public}s channels=%{public}s",
         round, PROBE_SO_ID, g_oh_dlsym ? "resolved" : "NULL",
         g_hilog_fd >= 0 ? "/dev/hilog+files" : "files-only");

    int ace_mapped = probe_t0_maps(round); /* T0 */

    /* T1: global scope before any explicit load. */
    dlerror();
    void *t1_promise = dlsym(RTLD_DEFAULT, "napi_create_promise");
    char *t1_err = dlerror();
    int t1_ok = (t1_promise != NULL && t1_err == NULL);
    if (t1_ok) {
        JLOG("T1[%s] dlsym(RTLD_DEFAULT,napi_create_promise) OK ptr=0x%{public}lx",
             round, (unsigned long)(uintptr_t)t1_promise);
    } else {
        JLOG("T1[%s] dlsym(RTLD_DEFAULT,napi_create_promise) FAIL ptr=0x%{public}lx err=%{public}s",
             round, (unsigned long)(uintptr_t)t1_promise,
             t1_err ? t1_err : "(null)");
    }
    probe_log_dlsym_default(round, "T1", "napi_create_threadsafe_function");

    /* T2 */
    void *h = probe_t2_dlopen(round);

    /* T3 (only meaningful after a successful T2) */
    int t3_default_ok = 0;
    if (h) {
        dlerror();
        void *t3p = dlsym(RTLD_DEFAULT, "napi_create_promise");
        char *t3e = dlerror();
        t3_default_ok = (t3p != NULL && t3e == NULL);
        probe_t3(round, h);
    } else {
        JLOG("T3[%s] SKIPPED (no T2 handle)", round);
    }

    /* T4: 项目负责人 adjudication. */
    const char *verdict;
    const char *branch;
    int code;
    if (t1_ok) {
        verdict = "GLOBAL_RESTORED";
        branch = "B0_TIMING_OK";
        code = 3;
    } else if (ace_mapped <= 0) {
        verdict = "NOT_MAPPED";
        branch = "B1_NOT_MAPPED";
        code = 0;
    } else if (h && t3_default_ok) {
        verdict = "LOADED_NOT_GLOBAL";
        branch = "B2_LOADED_NOT_GLOBAL";
        code = 1;
    } else if (h) {
        verdict = "LOADED_NOT_GLOBAL";
        branch = "B2_HALF(handle-resolve-also-fails)";
        code = 1;
    } else {
        verdict = "NS_BLOCKED";
        branch = "B3_NS_BLOCKED";
        code = 2;
    }
    JLOG("T4[%s][%{public}s] PROBE_VERDICT: %{public}s", round, PROBE_SO_ID,
         verdict);
    JLOG("T4[%s][%{public}s] PROBE_BRANCH: %{public}s", round, PROBE_SO_ID,
         branch);
    JLOG("PROBE-ROUND[%s] end", round);
    return code;
}

/* ROUND2D: delayed re-run 3s after load -- surrogate for the "engine fully
 * initialized" round when ArkTS cannot reach the explicit entry (emulator:
 * main-so NAPI registration path unavailable). Standalone probe so uses this
 * as its ROUND2 evidence source. */
static void *probe_delay_thread(void *arg) {
    (void)arg;
    struct timespec ts = {3, 0};
    nanosleep(&ts, NULL);
    probe_body("ROUND2D");
    return NULL;
}

/* ROUND1: constructor -- runs while the runtime dlopens this .so. */
__attribute__((constructor)) static void jmail_napi_probe_ctor(void) {
    probe_log_init();
    JLOG("ROUND1 constructor fired (so=%{public}s)", PROBE_SO_ID);
    probe_body("ROUND1");
    pthread_t t;
    if (pthread_create(&t, NULL, probe_delay_thread, NULL) == 0) {
        pthread_detach(t);
    } else {
        JLOG("ROUND2D thread spawn FAILED (so=%{public}s)", PROBE_SO_ID);
    }
}

/* ROUND2 entry: explicitly exported (Rust #[no_mangle] re-export
 * napi_jprobe_run -> this impl; dlsym-able as libjmail_core_ohos.so symbol).
 * Verdict codes: 0 NOT_MAPPED / 1 LOADED_NOT_GLOBAL / 2 NS_BLOCKED /
 * 3 GLOBAL_RESTORED(B0 timing). */
int napi_jprobe_run_impl(void) { return probe_body("ROUND2"); }

/* ── Standalone probe so NAPI surface (#ifdef PROBE_STANDALONE only) ──
 * Weak NAPI externs (zero hard UND in the whole .so) so the standalone probe
 * loads on BOTH runtimes: emulator API 19 (NAPI slots stay 0 -> registration
 * degrades to no-op, import still succeeds, constructor + delayed thread run)
 * and device API 26 (slots filled -> "jprobeRun" exported -> ArkTS can fire
 * the explicit ROUND2 entry). The main-so build never compiles this block
 * (its Rust napi_register_module_v1 owns registration). */
#ifdef PROBE_STANDALONE

typedef void *probe_napi_env;
typedef void *probe_napi_value;
typedef void *probe_napi_cbinfo;
typedef probe_napi_value (*probe_napi_cb)(probe_napi_env, probe_napi_cbinfo);

extern probe_napi_value napi_create_function(probe_napi_env, const char *,
                                             size_t, probe_napi_cb, void *,
                                             probe_napi_value *)
    __attribute__((weak));
extern int napi_set_named_property(probe_napi_env, probe_napi_value,
                                   const char *, probe_napi_value)
    __attribute__((weak));
extern int napi_create_int32(probe_napi_env, int, probe_napi_value *)
    __attribute__((weak));

static probe_napi_value jprobe_run_cb(probe_napi_env env,
                                      probe_napi_cbinfo info) {
    (void)info;
    probe_napi_value out = NULL;
    if (napi_create_int32) {
        napi_create_int32(env, napi_jprobe_run_impl(), &out);
    }
    return out;
}

__attribute__((visibility("default")))
void *napi_register_module_v1(void *env, void *exports) {
    if (napi_create_function && napi_set_named_property) {
        probe_napi_value fn = NULL;
        if (napi_create_function((probe_napi_env)env, "jprobeRun", 8,
                                 jprobe_run_cb, NULL, &fn) == 0 && fn) {
            napi_set_named_property((probe_napi_env)env,
                                    (probe_napi_value)exports, "jprobeRun",
                                    fn);
        }
    }
    return exports;
}

#endif /* PROBE_STANDALONE */
