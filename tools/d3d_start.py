"""Windows x64 diagnostic. Time a fresh hardware D3D11 device and ANGLE import.

Run once per process with an absolute or relative ANGLE DLL directory and
adapter LUID. Compare against native eglInitialize traces, never a release gate.
"""
import argparse
import ctypes as c
import json
from pathlib import Path
import sys
import time
import uuid

P = c.c_void_p
U = c.c_uint32


class AdapterDesc(c.Structure):
    _fields_ = [("name", c.c_wchar * 128), ("ids", U * 4),
                ("memory", c.c_size_t * 3), ("luid", c.c_uint64), ("flags", U)]


def call(obj, slot, *types):
    table = c.cast(obj, c.POINTER(c.POINTER(P)))[0]
    return c.WINFUNCTYPE(c.c_int32, P, *types)(table[slot])


def check(hr):
    if hr < 0:
        raise OSError(f"HRESULT {hr & 0xffffffff:#x}")


def main(marker=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("luid", type=int)
    parser.add_argument("--angle", action="store_true", help="let ANGLE create D3D11 by LUID")
    args = parser.parse_args()
    if sys.platform != "win32" or c.sizeof(P) != 8:
        parser.error("requires 64-bit Windows")
    folder = args.directory.resolve(strict=True)
    times = {}
    start = time.perf_counter_ns()
    last = start

    def mark(stage):
        nonlocal last
        now = time.perf_counter_ns()
        times[stage] = (now - last) // 1000
        last = now

    # Match the renderer DLL search policy. Keep both libraries live.
    gles = c.WinDLL(str(folder / "libGLESv2.dll"), winmode=0x900)
    egl = c.WinDLL(str(folder / "libEGL.dll"), winmode=0x900)
    egl.eglGetProcAddress.restype = P

    def extension(name, result, *types):
        address = egl.eglGetProcAddress(name)
        if not address:
            raise RuntimeError(name)
        return c.WINFUNCTYPE(result, *types)(address)

    create = extension(b"eglCreateDeviceANGLE", P, U, P, P)
    release = extension(b"eglReleaseDeviceANGLE", U, P)
    platform = extension(b"eglGetPlatformDisplayEXT", P, U, P, P)
    mark("libraries")
    if args.angle:
        # Match the desktop EGL platform attributes, including ANGLE's display key.
        egl.eglQueryString.restype = c.c_char_p
        extensions = (egl.eglQueryString(None, 0x3055) or b"").split()
        if b"EGL_ANGLE_platform_angle_d3d_luid" not in extensions:
            raise RuntimeError("No ANGLE LUID selection")
        hi, lo = args.luid >> 32, args.luid & 0xffffffff
        attrs = [0x3203, 0x3208, 0x34a0, hi, 0x34a1, lo]
        if b"EGL_ANGLE_platform_angle_device_id" in extensions:
            attrs.extend([0x34d6, hi, 0x34d7, lo])
        attrs.append(0x3038)
        display = platform(0x3202, None, (U * len(attrs))(*attrs))
        if not display:
            raise RuntimeError("Cannot select D3D11 display")
        mark("platform")
        dxgi_device, adapter = P(), P()
        try:
            if marker:
                marker("create-start")
            if not egl.eglInitialize(P(display), None, None):
                raise RuntimeError("Cannot initialize ANGLE")
            mark("egl_initialize")
            if marker:
                marker("create-stop")
            # Validate the actual adapter after the timed region. EGL owns
            # the device pointers. Release only the COM references acquired here.
            query = extension(b"eglQueryDisplayAttribEXT", U, P, U, P)
            attrib = extension(b"eglQueryDeviceAttribEXT", U, P, U, P)
            dev, d3d = P(), P()
            if not (query(display, 0x322c, c.byref(dev)) and dev and
                    attrib(dev, 0x33a1, c.byref(d3d)) and d3d):
                raise RuntimeError("ANGLE device query failed")
            iid = uuid.UUID("54ec77fa-1377-44e6-8c32-88fd5f44c84c").bytes_le
            check(call(d3d, 0, P, P)(d3d, iid, c.byref(dxgi_device)))
            check(call(dxgi_device, 7, P)(dxgi_device, c.byref(adapter)))
            desc = AdapterDesc()
            check(call(adapter, 8, P)(adapter, c.byref(desc)))
            if desc.luid != args.luid:
                raise RuntimeError("ANGLE adapter mismatch")
            print(json.dumps(dict(adapter=desc.name, luid=desc.luid, us=times)))
        finally:
            for obj in (adapter, dxgi_device):
                if obj:
                    call(obj, 2)(obj)
            egl.eglTerminate(P(display))
        return
    dxgi = c.WinDLL("dxgi.dll", winmode=0x800)
    factory = P()
    iid = uuid.UUID("770aae78-f26f-4dba-a829-253c83d1b387").bytes_le
    check(dxgi.CreateDXGIFactory1(iid, c.byref(factory)))
    mark("factory")
    adapter, device, context = P(), P(), P()
    display = imported = None
    try:
        index = 0
        while True:
            # IDXGIFactory1::EnumAdapters1 and IDXGIAdapter1::GetDesc1.
            check(call(factory, 12, U, P)(factory, index, c.byref(adapter)))
            desc = AdapterDesc()
            check(call(adapter, 10, P)(adapter, c.byref(desc)))
            if desc.luid == args.luid and not desc.flags & 2:
                break
            call(adapter, 2)(adapter)
            adapter = P()
            index += 1
        mark("enumerate")
        d3d = c.WinDLL("d3d11.dll", winmode=0x800)
        levels = (U * 4)(0xb100, 0xb000, 0xa100, 0xa000)
        mark("d3d_library")
        if marker:
            marker("create-start")
        check(d3d.D3D11CreateDevice(adapter, 0, None, 0, levels, len(levels), 7,
                                    c.byref(device), None, c.byref(context)))
        mark("create_device")
        if marker:
            marker("create-stop")
        imported = create(0x33a1, device, None)  # EGL_D3D11_DEVICE_ANGLE
        if not imported:
            raise RuntimeError("ANGLE rejected D3D11 device")
        display = platform(0x313f, imported, None)  # EGL_PLATFORM_DEVICE_EXT
        mark("import")
        if not display or not egl.eglInitialize(P(display), None, None):
            raise RuntimeError("Cannot initialize imported display")
        mark("initialize")
        times["total"] = (last - start) // 1000
        print(json.dumps(dict(adapter=desc.name, luid=desc.luid, us=times)))
    finally:
        if display:
            egl.eglTerminate(P(display))
        if imported:
            release(imported)
        for obj in (context, device, adapter, factory):
            if obj:
                call(obj, 2)(obj)
        del gles


if __name__ == "__main__":
    main()
