/* SPDX-License-Identifier: GPL-2.0-only */
/* Bounded shutdown and a read-only snapshot of compositor telemetry.
 * Runs once at orderly shutdown, not on the render loop. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include "init.h"
#include "guardian/ultra_guard.h"

enum { TAIL_BYTES = 256 * 1024, MAX_LINES = 128, MAX_LINE = 1024, SLEEP_MS = 25 };
struct line_ref { size_t start, length; };

static int64_t clock_ms(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t) != 0) return -1;
    return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

bool reap_until(unsigned timeout_ms) {
    if (timeout_ms > 5000) return false;
    int64_t start = clock_ms();
    if (start < 0) return false;
    /* Even continuous SIGCHLD or EINTR must not bypass the absolute deadline. */
    for (;;) {
        for (unsigned n = 0; n < 128; ++n) {
            pid_t child = waitpid(-1, NULL, WNOHANG);
            if (child > 0) continue;
            if (child < 0 && errno == ECHILD) return true;
            if (child < 0 && errno != EINTR) return false;
            break;
        }
        int64_t now = clock_ms();
        if (now < 0 || now < start || now - start >= (int64_t)timeout_ms) return false;
        int64_t left = (int64_t)timeout_ms - (now - start);
        struct timespec pause = {0, (long)(left < SLEEP_MS ? left : SLEEP_MS) * 1000000L};
        (void)nanosleep(&pause, NULL);
    }
}

/* Match a complete bounded record, including field names, order and units.
 * # is a decimal u64, ? an optional histogram bucket, ! a bool, @ a stage. */
static bool metric_schema(const char *p, size_t n, const char *fmt) {
    static const char *const stages[] = {
        "idle", "setup", "dispatch", "vulkan", "kms", "restore", "cleanup"
    };
    const char *end = p + n;
    while (*fmt) {
        char kind = *fmt++;
        if (kind == '#' || kind == '?') {
            if (kind == '?') {
                if (end-p >= 4 && !memcmp(p, "None", 4)) { p += 4; continue; }
                if (end-p < 5 || memcmp(p, "Some(", 5)) return false;
                p += 5;
            }
            const char *start = p;
            uint64_t value = 0;
            while (p < end && *p >= '0' && *p <= '9') {
                unsigned d = (unsigned)(*p++ - '0');
                if (p-start > 20 || value > (UINT64_MAX-d)/10) return false;
                value = value*10 + d;
            }
            if (p == start) return false;
            if (kind == '?' && (value > 128 || p == end || *p++ != ')')) return false;
        } else if (kind == '!') {
            if (end-p >= 4 && !memcmp(p, "true", 4)) p += 4;
            else if (end-p >= 5 && !memcmp(p, "false", 5)) p += 5;
            else return false;
        } else if (kind == '@') {
            size_t i = 0;
            for (; i < ULTRA_LEN(stages); ++i) {
                size_t len = strlen(stages[i]);
                if ((size_t)(end-p) >= len && !memcmp(p, stages[i], len)) { p += len; break; }
            }
            if (i == ULTRA_LEN(stages)) return false;
        } else if (p == end || *p++ != kind) return false;
    }
    return p == end;
}

static bool metric_line(const char *p, size_t n) {
    static const char *const schemas[] = {
        "GRAFITO_GUARDIAN_STALL stage=@ elapsed_ms=# action=report_only recovery=existing_seat_supervisor",
        "GRAFITO_GUARDIAN_PROGRESS_RESUMED previous_stage=@ now_stage=@",
        "GRAFITO_VULKAN_WAIT_STATS driver_wait_timeouts=# seat_services=# early_timeouts=# quantum_ms=4 deadline_ms=2000 busy_spin=false independent_wayland_dispatch=readiness_only",
        "GRAFITO_VULKAN_WAIT_WINDOW driver_wait_timeouts=# seat_services=# early_timeouts=# scope=cumulative",
        "GRAFITO_VULKAN_GPU_STATS enabled=! samples=# unavailable=# mean_us=# p95_ms=? scope=compositor_gpu_commands_excluding_capture",
        "GRAFITO_VULKAN_GPU_WINDOW enabled=! samples=# unavailable=# mean_us=# p95_ms=? scope=compositor_gpu_commands_excluding_capture",
        "GRAFITO_SHM_TRANSFER_STATS full=# partial=# bytes=# scope=main_atlas",
        "GRAFITO_SCREENSHOT_STATS copies=# files=# bytes=# continuous_readback=0 busy=# post_flip_copy_max_us=# async_png=true",
        "GRAFITO_DESKTOP_WORK skipped_hidden_rounds=#"
    };
    static const char *const keys[] = {
        "GRAFITO_STARTUP_STAGE", "GRAFITO_FRAME_WINDOW", "GRAFITO_CADENCE",
        "GRAFITO_FRAME_TIMING", "GRAFITO_PRESENT_PHASES", "GRAFITO_RENDER_PHASES",
        "GRAFITO_INPUT_PHASES", "GRAFITO_CLIENT_DMA_STATS", "GRAFITO_KMS_EVENT_STATS",
        "GRAFITO_KMS_ROUTE_TOTAL", "GRAFITO_OUTPUT_TRANSACTIONS", "GRAFITO_MAILBOX_ADVICE",
        "GRAFITO_DIRECT_RESTORE_PASS", "GRAFITO_SESSION_INPUT_EXIT", "GRAFITO_LIVE_FLIPS",
        "GRAFITO_GUARDIAN_STOP"
    };
    if (!n || n > MAX_LINE) return false;
    for (size_t i = 0; i < ULTRA_LEN(schemas); ++i) {
        if (metric_schema(p, n, schemas[i])) return true;
    }
    bool known = false;
    for (size_t i = 0; i < ULTRA_LEN(keys); ++i) {
        size_t k = strlen(keys[i]);
        if (n >= k && memcmp(p, keys[i], k) == 0 && (n == k || p[k] == ' ')) {
            known = true; break;
        }
    }
    if (!known) return false;
    /* Only conservative ASCII metric syntax. Never raw application output,
     * keyboard data, file paths, control characters or arbitrary binary. */
    for (size_t i = 0; i < n; ++i) {
        unsigned char c = (unsigned char)p[i];
        if (!((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
              (c >= '0' && c <= '9') || c == ' ' || c == '_' || c == '-' ||
              c == '=' || c == '.' || c == ':' || c == '(' || c == ')' || c == ',')) return false;
    }
    return true;
}

static bool write_full(int fd, const char *p, size_t n) {
    while (n) {
        ssize_t got = write(fd, p, n);
        if (got < 0 && errno == EINTR) continue;
        if (got <= 0) return false;
        p += got; n -= (size_t)got;
    }
    return true;
}

/* Returns 1 if published, 0 if absent/no complete metrics, -1 on I/O or
 * untrusted input. The previous report survives every failure before rename.
 * Only caller-provided fixed diagnostic basenames are permitted. */
int snapshot_grafito_metrics(const char *source, const char *dir, const char *name,
                             unsigned owner) {
    if (!name || (strcmp(name, "grafito-experimental-ultimo.txt") &&
                  strcmp(name, "grafito-estable-ultimo.txt"))) return -1;
    int in = open(source, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (in < 0) return errno == ENOENT ? 0 : -1;
    struct stat st;
    if (fstat(in, &st) != 0 || !S_ISREG(st.st_mode) || st.st_uid != (uid_t)owner ||
        st.st_size < 0) { close(in); return -1; }
    if (st.st_size == 0) { close(in); return 0; }
    size_t n = st.st_size > TAIL_BYTES ? TAIL_BYTES : (size_t)st.st_size;
    off_t offset = st.st_size - (off_t)n;
    char *buf = malloc(n);
    if (!buf) { close(in); return -1; }
    ssize_t got = pread(in, buf, n, offset);
    close(in);
    if (got != (ssize_t)n) { free(buf); return -1; }

    /* Walk backwards through COMPLETE lines. Never publish a partial last
     * record, or the first clipped record of a tail snapshot. */
    struct line_ref lines[MAX_LINES];
    size_t count = 0, end = n;
    while (end > 0 && buf[end - 1] != '\n') --end;
    while (end > 0 && count < MAX_LINES) {
        size_t last = end - 1, begin = last;
        while (begin > 0 && buf[begin - 1] != '\n') --begin;
        if (begin == 0 && offset > 0) break;
        size_t length = last - begin;
        if (metric_line(buf + begin, length)) lines[count++] = (struct line_ref){begin, length};
        end = begin;
    }
    if (!count) { free(buf); return 0; }
    int dfd = open(dir, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
    if (dfd < 0) { free(buf); return -1; }
    struct stat ds;
    if (fstat(dfd, &ds) || ds.st_uid != (uid_t)owner) {
        close(dfd); free(buf); return -1;
    }
    char temp[96], header[160];
    int64_t now = clock_ms();
    int tn = snprintf(temp, sizeof(temp), ".%s-%jd-%" PRId64 ".tmp", name, (intmax_t)getpid(), now);
    int hn = snprintf(header, sizeof(header),
        "ULTRA_GRAFITO_METRICS scope=shutdown_snapshot source_bytes=%jd scanned_bytes=%zu lines=%zu truncated=%s\n",
        (intmax_t)st.st_size, n, count, (offset > 0 || end > 0) ? "true" : "false");
    int out = -1;
    if (now >= 0 && tn > 0 && (size_t)tn < sizeof(temp) && hn > 0 && (size_t)hn < sizeof(header))
        out = openat(dfd, temp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0644);
    if (out < 0) { close(dfd); free(buf); return -1; }
    bool ok = write_full(out, header, (size_t)hn);
    for (size_t i = count; i > 0 && ok; --i)
        ok = write_full(out, buf + lines[i-1].start, lines[i-1].length) && write_full(out, "\n", 1);
    free(buf);
    if (ok) ok = fsync(out) == 0;
    if (close(out) != 0) ok = false;
    if (ok) ok = renameat(dfd, temp, dfd, name) == 0;
    if (!ok) (void)unlinkat(dfd, temp, 0);
    else if (fsync(dfd) != 0) ok = false;
    close(dfd);
    return ok ? 1 : -1;
}

void preserve_grafito_reports(void) {
    const char *root = windows_dir();
    if (!root) return;
    char dir[256];
    int n = snprintf(dir, sizeof(dir), "%s/informe", root);
    if (n <= 0 || (size_t)n >= sizeof(dir)) return;
    const char *const sessions[][2] = {
        {"/arch/run/ultra-escritorio/grafito.log", "grafito-estable-ultimo.txt"},
        {"/arch/run/ultra-escritorio/grafito-experimental.log", "grafito-experimental-ultimo.txt"}
    };
    for (size_t i = 0; i < ULTRA_LEN(sessions); ++i) {
        int result = snapshot_grafito_metrics(sessions[i][0], dir, sessions[i][1], 0);
        if (result > 0) report("VERDE", "INFORME-GRAFITO", sessions[i][1]);
        else if (result < 0) report("AMARILLO", "INFORME-GRAFITO", "no se pudo preservar el nuevo resumen");
    }
}
