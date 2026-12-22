"""What `list-baseline.py` asks the machine: what it is, whether it is quiet, and how much memory a
child process took at its peak. Linux, macOS and Windows.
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

# A load average above this, or on Windows this share of the processors in use, is another program
# at work.
QUIET_LOAD = 1.5
QUIET_SHARE = 0.10


class RunFailed(Exception):
    """A child process failed; its own message is the text."""


def run_json(command: list[str]) -> dict:
    """Runs `command`, which prints one JSON object, and adds the process's peak memory where it
    could not tell it itself."""
    child = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    out = child.stdout.read()
    err = child.stderr.read()
    peak = None
    if sys.platform == "darwin":
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        peak = usage.ru_maxrss // 1024
    else:
        child.wait()
        if sys.platform == "win32":
            peak = _windows_peak_kib(int(child._handle))
    if child.returncode != 0:
        raise RunFailed(f"{' '.join(command)}: {err.strip() or child.returncode}")
    answer = json.loads(out)
    if peak is not None and answer.get("peak_kib", 0) is None:
        answer["peak_kib"] = peak
    return answer


def _windows_peak_kib(handle: int) -> int:
    """The peak working set of a process that has ended and whose handle is still open."""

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

    counters = Counters()
    counters.cb = ctypes.sizeof(counters)
    ask = ctypes.WinDLL("kernel32", use_last_error=True).K32GetProcessMemoryInfo
    ask.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong]
    if not ask(handle, ctypes.byref(counters), counters.cb):
        raise ctypes.WinError(ctypes.get_last_error())
    return counters.PeakWorkingSetSize // 1024


def _windows_share_in_use(seconds: float) -> float:
    def times() -> tuple[int, int]:
        idle, kernel, user = (ctypes.c_ulonglong() for _ in range(3))
        ctypes.windll.kernel32.GetSystemTimes(
            ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user)
        )
        # The kernel's time includes the idle time.
        return idle.value, kernel.value + user.value

    idle, every = times()
    time.sleep(seconds)
    idle_after, every_after = times()
    return 1 - (idle_after - idle) / max(every_after - every, 1)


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


def load() -> float:
    """How busy the machine is: the load average, or on Windows the share of processor time in
    use over a second."""
    if sys.platform == "win32":
        return round(_windows_share_in_use(1.0), 3)
    return round(os.getloadavg()[0], 2)


def wait_until_quiet(patience: float) -> tuple[bool, float]:
    """Gives a build's load time to fall; answers whether the machine is quiet, and its load."""
    limit = QUIET_SHARE if sys.platform == "win32" else QUIET_LOAD
    give_up = time.monotonic() + patience
    while True:
        now = load()
        if now <= limit or time.monotonic() >= give_up:
            return now <= limit, now
        time.sleep(10)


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
