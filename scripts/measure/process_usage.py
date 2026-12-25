"""What macOS counts for a process: CPU, footprint and disk, read without a tool's own cost."""

import ctypes
import subprocess
from collections import namedtuple

RUSAGE_INFO_V4 = 4

FIELDS = (
    "user_time system_time pkg_idle_wkups interrupt_wkups pageins wired_size resident_size "
    "phys_footprint proc_start_abstime proc_exit_abstime child_user_time child_system_time "
    "child_pkg_idle_wkups child_interrupt_wkups child_pageins child_elapsed_abstime "
    "diskio_bytesread diskio_byteswritten cpu_time_qos_default cpu_time_qos_maintenance "
    "cpu_time_qos_background cpu_time_qos_utility cpu_time_qos_legacy cpu_time_qos_user_initiated "
    "cpu_time_qos_user_interactive billed_system_time serviced_system_time logical_writes "
    "lifetime_max_phys_footprint instructions cycles billed_energy serviced_energy "
    "interval_max_phys_footprint runnable_time"
).split()


class RusageInfoV4(ctypes.Structure):
    """rusage_info_v4 of <sys/resource.h>."""

    _fields_ = [("uuid", ctypes.c_uint8 * 16)] + [(name, ctypes.c_uint64) for name in FIELDS]


class TimebaseInfo(ctypes.Structure):
    _fields_ = [("numerator", ctypes.c_uint32), ("denominator", ctypes.c_uint32)]


Usage = namedtuple("Usage", "cpu_seconds footprint disk_writes disk_reads")

system = ctypes.CDLL("/usr/lib/libSystem.dylib", use_errno=True)


def seconds_per_tick():
    timebase = TimebaseInfo()
    system.mach_timebase_info(ctypes.byref(timebase))
    return timebase.numerator / timebase.denominator / 1e9


SECONDS_PER_TICK = seconds_per_tick()


def usage_of(pid):
    info = RusageInfoV4()
    if system.proc_pid_rusage(pid, RUSAGE_INFO_V4, ctypes.byref(info)) != 0:
        raise ProcessLookupError(ctypes.get_errno(), f"no use to read of process {pid}")
    return Usage(
        cpu_seconds=(info.user_time + info.system_time) * SECONDS_PER_TICK,
        footprint=info.phys_footprint,
        disk_writes=info.diskio_byteswritten,
        disk_reads=info.diskio_bytesread,
    )


def descendants_of(pid):
    """Each process under `pid` as its pid and start, so a pid used again names another."""
    listed = subprocess.run(
        ["/bin/ps", "-axo", "pid=,ppid=,lstart="], capture_output=True, text=True, check=True
    )
    children, started = {}, {}
    for line in listed.stdout.splitlines():
        child, parent, start = line.split(None, 2)
        children.setdefault(int(parent), []).append(int(child))
        started[int(child)] = start.strip()
    found, waiting = {}, [pid]
    while waiting:
        for child in children.get(waiting.pop(), []):
            found[child] = started[child]
            waiting.append(child)
    return found


def still_running(processes):
    """Those of `descendants_of`'s answer that have not ended."""
    if not processes:
        return []
    listed = subprocess.run(
        ["/bin/ps", "-o", "pid=,lstart=", "-p", ",".join(map(str, processes))],
        capture_output=True,
        text=True,
    )
    lines = (line.split(None, 1) for line in listed.stdout.splitlines())
    return [int(pid) for pid, start in lines if processes[int(pid)] == start.strip()]
