#ifndef POP_METRICS_H
#define POP_METRICS_H
#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint64_t cpu_total, cpu_idle, net_down, net_up, disk_read, disk_write;
    double sampled_at;
    double cpu_pct, net_down_rate, net_up_rate, disk_rate;
    int initialized;
    char iface[64], disk[64];
} PopMetrics;

void pop_metrics_init(PopMetrics *m);
void pop_metrics_json(PopMetrics *m, char *out, size_t capacity);
#endif
