// Benchmark-only wrapper for documented Apple pthread QoS and Mach clock APIs.
#include <pthread.h>
#include <pthread/qos.h>
#include <mach/mach_time.h>
#include <mach/mach.h>
#include <stdint.h>

uint32_t pacer_qos(void) { return (uint32_t)qos_class_self(); }
int pacer_user_initiated(void) { return pthread_set_qos_class_self_np(QOS_CLASS_USER_INITIATED, 0); }
int pacer_mach_wait(uint64_t nanoseconds) {
    mach_timebase_info_data_t base;
    kern_return_t result = mach_timebase_info(&base);
    if (result != KERN_SUCCESS) return result;
    uint64_t ticks = (uint64_t)(((__uint128_t)nanoseconds * base.denom + base.numer - 1) / base.numer);
    return mach_wait_until(mach_absolute_time() + ticks);
}
