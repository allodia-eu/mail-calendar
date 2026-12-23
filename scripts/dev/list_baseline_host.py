"""What `list-baseline.py` asks the machine: what it is, whether other programs are at work, and how
much memory a child process took. Linux, macOS and Windows.
"""

from __future__ import annotations

import ctypes
import json
import os
import platform
import subprocess
import sys
import time
from pathlib import Path

import list_baseline_stats as stats

# Seconds of processor time the children took, where the system does not add it up (Windows).
_children_seconds = 0.0


class RunFailed(Exception):
    """A child process failed; its own message is the text."""


def run_json(command: list[str]) -> dict:
    """Runs `command`, which prints one JSON object, and adds what it could not tell of its own
    memory: on macOS its peak, on Windows its peak and, as the part that is no file's, the most
    private memory it had committed."""
    child = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    out = child.stdout.read()
    err = child.stderr.read()
    memory = {}
    if sys.platform == "darwin":
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        memory = {"peak_kib": usage.ru_maxrss // 1024}
    else:
        child.wait()
        if sys.platform == "win32":
            memory = _windows_usage(int(child._handle))
    if child.returncode != 0:
        raise RunFailed(f"{' '.join(command)}: {err.strip() or child.returncode}")
    answer = json.loads(out)
    return answer | {key: value for key, value in memory.items() if key in answer}


def _windows_usage(handle: int) -> dict:
    """The memory of a process that has ended and whose handle is still open. Its processor time is
    added to the children's."""

    class Counters(ctypes.Structure):
        _fields_ = [
            ("cb", ctypes.c_ulong),
            ("PageFaultCount", ctypes.c_ulong),
            ("PeakWorkingSetSize", ctypes.c_size_t),
            ("WorkingSetSize", ctypes.c_size_t),
            ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
            ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
            ("PagefileUsage", ctypes.c_size_t),
            ("PeakPagefileUsage", ctypes.c_size_t),
        ]

    global _children_seconds
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    counters = Counters()
    counters.cb = ctypes.sizeof(counters)
    ask = kernel32.K32GetProcessMemoryInfo
    ask.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong]
    if not ask(handle, ctypes.byref(counters), counters.cb):
        raise ctypes.WinError(ctypes.get_last_error())
    began, ended, kernel, user = (ctypes.c_ulonglong() for _ in range(4))
    times = kernel32.GetProcessTimes
    times.argtypes = [ctypes.c_void_p] * 5
    if not times(handle, *(ctypes.byref(at) for at in (began, ended, kernel, user))):
        raise ctypes.WinError(ctypes.get_last_error())
    _children_seconds += (kernel.value + user.value) / 1e7
    return {
        "peak_kib": counters.PeakWorkingSetSize // 1024,
        "anonymous_kib": counters.PeakPagefileUsage // 1024,
    }


def load_afresh(program: Path) -> None:
    """Reads `program` into the page cache anew. On Linux a process's peak memory includes the pages
    of its own program file, and how many are mapped depends on how the cache came to hold the file:
    two copies of one program were 6% apart until both were read in the same way."""
    if not hasattr(os, "posix_fadvise"):
        return
    with program.open("rb", buffering=0) as file:
        # Only pages already written out can be dropped.
        os.fsync(file.fileno())
        os.posix_fadvise(file.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)
        while file.read(1 << 20):
            pass


def _busy_seconds() -> float:
    """Processor time every program on the machine has used, added over the processors."""
    if sys.platform == "win32":
        idle, kernel, user = (ctypes.c_ulonglong() for _ in range(3))
        ctypes.windll.kernel32.GetSystemTimes(
            ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user)
        )
        # The kernel's time includes the idle time.
        return (kernel.value + user.value - idle.value) / 1e7
    ticks = os.sysconf("SC_CLK_TCK")
    if sys.platform == "darwin":
        library = ctypes.CDLL("/usr/lib/libSystem.dylib")
        library.mach_host_self.restype = ctypes.c_uint
        # HOST_CPU_LOAD_INFO: ticks in user, system, idle and nice.
        held, count = (ctypes.c_uint * 4)(), ctypes.c_uint(4)
        if library.host_statistics(library.mach_host_self(), 3, held, ctypes.byref(count)) != 0:
            raise RunFailed("macOS did not say how busy its processors are")
        user, system, _, nice = held
        return (user + system + nice) / ticks
    fields = Path("/proc/stat").read_text().split("\n", 1)[0].split()[1:9]
    user, nice, system, _idle, _waiting, interrupts, soft, stolen = map(int, fields)
    return (user + nice + system + interrupts + soft + stolen) / ticks


def _own_seconds() -> float:
    """Processor time of this program and the children it has waited for."""
    # User and system time of this program, then of its children; zero for the latter on Windows.
    return sum(os.times()[:4]) + _children_seconds


class Others:
    """How many processors other programs keep busy, from now on. The runs' own work is left out, so
    one limit serves before a campaign and in the middle of it. A load average cannot: it counts the
    runs."""

    def __init__(self) -> None:
        self._from = (time.monotonic(), _busy_seconds(), _own_seconds())

    def seconds(self) -> float:
        return time.monotonic() - self._from[0]

    def processors(self) -> float:
        at, busy, own = self._from
        used = (_busy_seconds() - busy) - (_own_seconds() - own)
        return round(max(used, 0.0) / max(time.monotonic() - at, 0.001), 2)


def wait_until_quiet(patience: float) -> tuple[bool, float]:
    """Gives other programs time to finish; answers whether they did, and how many processors they
    use now."""
    give_up = time.monotonic() + patience
    while True:
        reading = Others()
        time.sleep(5)
        others = reading.processors()
        if others <= stats.OTHERS_LIMIT or time.monotonic() >= give_up:
            return others <= stats.OTHERS_LIMIT, others


def _asked(*command: str) -> str:
    done = subprocess.run(command, capture_output=True, text=True, check=False)
    return done.stdout.strip()


def _processor() -> str:
    if sys.platform == "darwin":
        return _asked("sysctl", "-n", "machdep.cpu.brand_string")
    if sys.platform == "win32":
        import winreg

        path = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, path) as key:
            return winreg.QueryValueEx(key, "ProcessorNameString")[0].strip()
    for line in Path("/proc/cpuinfo").read_text().splitlines():
        if line.startswith("model name"):
            return line.split(":", 1)[1].strip()
    return platform.machine()


def _memory_gib() -> int:
    if sys.platform == "darwin":
        return round(int(_asked("sysctl", "-n", "hw.memsize")) / 2**30)
    if sys.platform == "win32":
        installed = ctypes.c_ulonglong()
        ctypes.windll.kernel32.GetPhysicallyInstalledSystemMemory(ctypes.byref(installed))
        return round(installed.value / 2**20)
    return round(os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") / 2**30)


def _system() -> str:
    if sys.platform == "darwin":
        return f"macOS {platform.mac_ver()[0]}"
    if sys.platform == "win32":
        return f"Windows {platform.version()}"
    name = platform.freedesktop_os_release().get("PRETTY_NAME", "Linux")
    return f"{name}, kernel {platform.release()}"


def describe(name: str) -> dict:
    """What a reader needs to know about the machine. Never its host name or its user."""
    facts = {
        "name": name,
        "processor": _processor(),
        "threads": os.cpu_count(),
        "memory_gib": _memory_gib(),
        "system": _system(),
        "architecture": platform.machine().lower(),
    }
    governor = Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
    if governor.exists():
        facts["cpu_governor"] = governor.read_text().strip()
    return facts
