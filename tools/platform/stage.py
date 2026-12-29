"""Check the Vulkan loader used by ash before either native platform probe."""
import ctypes
import sys


def main():
    if sys.platform == "win32":
        # Load from the system directory. Never stage driver binaries beside the probe.
        loader = ctypes.WinDLL("vulkan-1.dll", winmode=0x800)
    else:
        loader = ctypes.CDLL({"linux": "libvulkan.so.1", "darwin": "libvulkan.dylib"}[sys.platform])
    for name in ("vkGetInstanceProcAddr", "vkCreateInstance", "vkEnumeratePhysicalDevices"):
        getattr(loader, name)
        print(loader._name, "resolved", name)


if __name__ == "__main__":
    main()
