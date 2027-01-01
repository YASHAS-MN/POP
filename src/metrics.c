#define _POSIX_C_SOURCE 200809L
#include "metrics.h"
#include <dirent.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/statvfs.h>
#include <time.h>

static double now_seconds(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec / 1e9;
}
static int read_num(const char *path, long long *out) {
    FILE *f = fopen(path, "r");
    if (!f) return 0;
    int ok = fscanf(f, "%lld", out) == 1;
    fclose(f);
    return ok;
}
static int text_file(const char *path, char *buf, size_t cap) {
    FILE *f = fopen(path, "r");
    if (!f) return 0;
    int ok = fgets(buf, (int)cap, f) != NULL;
    fclose(f);
    if (ok) buf[strcspn(buf, "\r\n")] = 0;
    return ok;
}
static int hwmon(const char *name, double *temp) {
    DIR *dir = opendir("/sys/class/hwmon");
    if (!dir) return 0;
    int found = 0;
    struct dirent *ent;
    char path[512], found_name[128];
    while ((ent = readdir(dir))) {
        if (strncmp(ent->d_name, "hwmon", 5)) continue;
        snprintf(path, sizeof path, "/sys/class/hwmon/%s/name", ent->d_name);
        if (!text_file(path, found_name, sizeof found_name) || strcmp(name, found_name)) continue;
        snprintf(path, sizeof path, "/sys/class/hwmon/%s/temp1_input", ent->d_name);
        long long val;
        if (read_num(path, &val)) {
            *temp = val / 1000.0;
            found = 1;
            break;
        }
    }
    closedir(dir);
    return found;
}
static void cpu_times(uint64_t *total, uint64_t *idle) {
    FILE *f = fopen("/proc/stat", "r");
    if (!f) { *total = *idle = 0; return; }
    char b[400]; unsigned long long t[10] = {0};
    if (fgets(b, sizeof b, f)) {
        int n = sscanf(b, "cpu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu",
          &t[0], &t[1], &t[2], &t[3], &t[4], &t[5], &t[6], &t[7], &t[8], &t[9]);
        *total = 0;
        if (n >= 4) {
            // Guest time is already represented by user/nice; avoid double counting.
            for (int i = 0; i < n && i < 8; i++) *total += t[i];
        }
        *idle = t[3] + t[4];
    } else *total = *idle = 0;
    fclose(f);
}
static void mem_info(unsigned long long *total, unsigned long long *available,
                     unsigned long long *swap_total, unsigned long long *swap_free) {
    *total = *available = *swap_total = *swap_free = 0;
    FILE *f = fopen("/proc/meminfo", "r");
    if (!f) return;
    char line[128], key[64]; unsigned long long n;
    while (fgets(line, sizeof line, f)) {
        if (sscanf(line, "%63[^:]: %llu", key, &n) != 2) continue;
        if (!strcmp(key, "MemTotal")) *total = n;
        else if (!strcmp(key, "MemAvailable")) *available = n;
        else if (!strcmp(key, "SwapTotal")) *swap_total = n;
        else if (!strcmp(key, "SwapFree")) *swap_free = n;
    }
    fclose(f);
}
static void default_iface(char out[64]) {
    FILE *f = fopen("/proc/net/route", "r");
    if (!f) return;
    char line[256], iface[64], dest[32];
    if (!fgets(line, sizeof line, f)) { fclose(f); return; }
    while (fgets(line, sizeof line, f)) {
        if (sscanf(line, "%63s %31s", iface, dest) == 2 && !strcmp(dest, "00000000")) {
            snprintf(out, 64, "%s", iface);
            break;
        }
    }
    fclose(f);
}
static void net_times(const char *iface, uint64_t *down, uint64_t *up) {
    *down = *up = 0;
    FILE *f = fopen("/proc/net/dev", "r");
    if (!f) return;
    char line[512], name[64]; unsigned long long rx, tx, discard[14];
    while (fgets(line, sizeof line, f)) {
        char *sep = strchr(line, ':');
        if (!sep) continue;
        *sep = 0;
        if (sscanf(line, "%63s", name) != 1 || strcmp(name, iface)) continue;
        if (sscanf(sep + 1, "%llu %llu %llu %llu %llu %llu %llu %llu %llu",
              &rx, &discard[0], &discard[1], &discard[2], &discard[3],
              &discard[4], &discard[5], &discard[6], &tx) == 9) {
            *down = rx; *up = tx;
        }
        break;
    }
    fclose(f);
}
static void choose_disk(char out[64]) {
    DIR *d = opendir("/sys/block");
    if (!d) return;
    struct dirent *e;
    char preferred[64] = "";
    while ((e = readdir(d))) {
        if (!strncmp(e->d_name, "nvme", 4)) { snprintf(preferred, sizeof preferred, "%.63s", e->d_name); break; }
        if (!strncmp(e->d_name, "sd", 2) && !*preferred) snprintf(preferred, sizeof preferred, "%.63s", e->d_name);
    }
    closedir(d);
    snprintf(out, 64, "%s", preferred);
}
static void disk_times(const char *disk, uint64_t *read, uint64_t *write) {
    *read = *write = 0;
    if (!*disk) return;
    char path[180];
    snprintf(path, sizeof path, "/sys/block/%s/stat", disk);
    FILE *f = fopen(path, "r");
    if (!f) return;
    unsigned long long rdone, rmerge, rsect, rms, wdone, wmerge, wsect;
    if (fscanf(f, "%llu %llu %llu %llu %llu %llu %llu",
               &rdone, &rmerge, &rsect, &rms, &wdone, &wmerge, &wsect) == 7) {
        *read = rsect * 512ULL;
        *write = wsect * 512ULL;
    }
    fclose(f);
}
static void gpu_status(int *load, int *sleeping) {
    *load = -1; *sleeping = -1;
    DIR *pci = opendir("/sys/bus/pci/devices");
    if (pci) {
        struct dirent *e; char path[300];
        while ((e = readdir(pci))) {
            snprintf(path, sizeof path, "/sys/bus/pci/devices/%s/vendor", e->d_name);
            char name[40];
            if (!text_file(path, name, sizeof name) || strcmp(name, "0x10de")) continue;
            snprintf(path, sizeof path, "/sys/bus/pci/devices/%s/power/runtime_status", e->d_name);
            if (text_file(path, name, sizeof name)) *sleeping = strcmp(name, "suspended") == 0 ? 1 : 0;
            break;
        }
        closedir(pci);
    }
    // AMD integrated GPU only: don't wake NVIDIA via nvidia-smi.
    DIR *drm = opendir("/sys/class/drm");
    if (!drm) return;
    struct dirent *e; char path[300], vendor[40]; long long busy;
    while ((e = readdir(drm))) {
        if (strncmp(e->d_name, "card", 4) || strchr(e->d_name, '-')) continue;
        snprintf(path, sizeof path, "/sys/class/drm/%s/device/vendor", e->d_name);
        if (!text_file(path, vendor, sizeof vendor) || strcmp(vendor, "0x1002")) continue;
        snprintf(path, sizeof path, "/sys/class/drm/%s/device/gpu_busy_percent", e->d_name);
        if (read_num(path, &busy) && busy >= 0 && busy <= 100) *load = (int)busy;
        break;
    }
    closedir(drm);
}
static void power_supply(long long *battery, long long *ac) {
    *battery = *ac = -1;
    DIR *dir = opendir("/sys/class/power_supply");
    if (!dir) return;
    struct dirent *e;
    char path[512], type[64], scope[64];
    int any_adapter = 0;
    while ((e = readdir(dir))) {
        if (e->d_name[0] == '.') continue;
        if (snprintf(path, sizeof path, "/sys/class/power_supply/%s/type", e->d_name) >= (int)sizeof path) continue;
        if (!text_file(path, type, sizeof type)) continue;
        if (snprintf(path, sizeof path, "/sys/class/power_supply/%s/scope", e->d_name) >= (int)sizeof path) continue;
        if (text_file(path, scope, sizeof scope) && !strcmp(scope, "Device")) continue;
        if (!strcmp(type, "Battery")) {
            long long capacity;
            if (snprintf(path, sizeof path, "/sys/class/power_supply/%s/capacity", e->d_name) >= (int)sizeof path) continue;
            if (*battery < 0 && read_num(path, &capacity) && capacity >= 0 && capacity <= 100) *battery = capacity;
        } else {
            long long online;
            if (snprintf(path, sizeof path, "/sys/class/power_supply/%s/online", e->d_name) >= (int)sizeof path) continue;
            if (read_num(path, &online) && (online == 0 || online == 1)) {
                if (!any_adapter || online > *ac) *ac = online;
                any_adapter = 1;
            }
        }
    }
    closedir(dir);
}
void pop_metrics_init(PopMetrics *m) {
    memset(m, 0, sizeof *m);
    default_iface(m->iface);
    choose_disk(m->disk);
    cpu_times(&m->cpu_total, &m->cpu_idle);
    net_times(m->iface, &m->net_down, &m->net_up);
    disk_times(m->disk, &m->disk_read, &m->disk_write);
    m->sampled_at = now_seconds();
    m->initialized = 1;
}
void pop_metrics_json(PopMetrics *m, char *out, size_t cap) {
    double now = now_seconds();
    if (!m->initialized) pop_metrics_init(m);
    if (now - m->sampled_at >= 1.0) {
        uint64_t ct, ci, nd, nu, dr, dw;
        cpu_times(&ct, &ci);
        if (ct > m->cpu_total && ci >= m->cpu_idle)
            m->cpu_pct = 100.0 * (1.0 - (double)(ci - m->cpu_idle) / (double)(ct - m->cpu_total));
        if (m->cpu_pct < 0) m->cpu_pct = 0;
        if (m->cpu_pct > 100) m->cpu_pct = 100;
        // Follow changes from Ethernet to Wi-Fi without requiring restart.
        char iface[64] = "";
        default_iface(iface);
        if (strcmp(iface, m->iface)) {
            snprintf(m->iface, sizeof m->iface, "%s", iface);
            m->net_down = m->net_up = 0;
        }
        net_times(m->iface, &nd, &nu);
        disk_times(m->disk, &dr, &dw);
        double dt = now - m->sampled_at;
        m->net_down_rate = nd >= m->net_down ? (nd - m->net_down) / dt : 0;
        m->net_up_rate = nu >= m->net_up ? (nu - m->net_up) / dt : 0;
        m->disk_rate = dr >= m->disk_read && dw >= m->disk_write ?
                       (dr - m->disk_read + dw - m->disk_write) / dt : 0;
        m->net_down = nd; m->net_up = nu;
        m->disk_read = dr; m->disk_write = dw;
        m->cpu_total = ct; m->cpu_idle = ci;
        m->sampled_at = now;
    }
    unsigned long long total, avail, swap_total, swap_free;
    mem_info(&total, &avail, &swap_total, &swap_free);
    double temp = 0;
    int has_temp = hwmon("k10temp", &temp);
    if (!has_temp) has_temp = hwmon("coretemp", &temp);
    struct statvfs st;
    double storage_used = -1, storage_total = -1;
    if (!statvfs("/", &st) && st.f_blocks) {
        storage_total = (double)st.f_frsize * st.f_blocks / 1073741824.0;
        storage_used = (double)st.f_frsize * (st.f_blocks - st.f_bfree) / 1073741824.0;
    }
    long long battery = -1, ac = -1;
    power_supply(&battery, &ac);
    int gpu = -1, dgpu_sleep = -1;
    gpu_status(&gpu, &dgpu_sleep);
    double uptime = now;
    FILE *f = fopen("/proc/uptime", "r");
    if (f) { if (fscanf(f, "%lf", &uptime) != 1) uptime = now; fclose(f); }
    // JSON numeric values only; unavailable sensors use -1, not fabricated zeros.
    snprintf(out, cap,
      "{\"cpu\":%.1f,\"cpu_temp\":%.1f,\"cpu_temp_available\":%s,"
      "\"ram_used_mib\":%.1f,\"ram_total_mib\":%.1f,\"swap_used_mib\":%.1f,"
      "\"battery\":%lld,\"ac\":%lld,\"amd_gpu\":%d,\"nvidia_sleeping\":%d,"
      "\"net_down_bps\":%.0f,\"net_up_bps\":%.0f,\"disk_bps\":%.0f,"
      "\"storage_used_gib\":%.1f,\"storage_total_gib\":%.1f,\"uptime_sec\":%.0f}",
      m->cpu_pct, has_temp ? temp : -1.0, has_temp ? "true":"false",
      (total > avail ? total - avail : 0) / 1024.0, total / 1024.0,
      (swap_total > swap_free ? swap_total - swap_free : 0) / 1024.0,
      battery, ac, gpu, dgpu_sleep,
      m->net_down_rate, m->net_up_rate, m->disk_rate,
      storage_used, storage_total, uptime);
}
