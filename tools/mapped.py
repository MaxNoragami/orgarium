"""Exit 0 when the X display in $DISPLAY has a mapped top-level window larger than 50 px that is not a popup; 1 otherwise."""
import ctypes as C
import sys

x = C.CDLL("libX11.so.6")
x.XDefaultRootWindow.restype = C.c_ulong
x.XDefaultRootWindow.argtypes = [C.c_void_p]
x.XQueryTree.argtypes = [C.c_void_p, C.c_ulong, C.POINTER(C.c_ulong), C.POINTER(C.c_ulong),
                         C.POINTER(C.POINTER(C.c_ulong)), C.POINTER(C.c_uint)]


class Attrs(C.Structure):
    _fields_ = [("x", C.c_int), ("y", C.c_int), ("width", C.c_int), ("height", C.c_int),
                ("border_width", C.c_int), ("depth", C.c_int), ("visual", C.c_void_p),
                ("root", C.c_ulong), ("c_class", C.c_int), ("bit_gravity", C.c_int),
                ("win_gravity", C.c_int), ("backing_store", C.c_int), ("backing_planes", C.c_ulong),
                ("backing_pixel", C.c_ulong), ("save_under", C.c_int), ("colormap", C.c_ulong),
                ("map_installed", C.c_int), ("map_state", C.c_int), ("all_event_masks", C.c_long),
                ("your_event_mask", C.c_long), ("do_not_propagate_mask", C.c_long),
                ("override_redirect", C.c_int), ("screen", C.c_void_p)]


x.XGetWindowAttributes.argtypes = [C.c_void_p, C.c_ulong, C.POINTER(Attrs)]
x.XOpenDisplay.restype = C.c_void_p


def windows(d):
    root, parent, kids, n = C.c_ulong(), C.c_ulong(), C.POINTER(C.c_ulong)(), C.c_uint()
    x.XQueryTree(d, x.XDefaultRootWindow(d), C.byref(root), C.byref(parent), C.byref(kids), C.byref(n))
    found = []
    for i in range(n.value):
        a = Attrs()
        x.XGetWindowAttributes(d, kids[i], C.byref(a))
        if a.map_state == 2 and a.width > 50 and a.height > 50 and not a.override_redirect:
            found.append(kids[i])
    return found


if __name__ == "__main__":
    display = x.XOpenDisplay(None)
    sys.exit(0 if display and windows(display) else 1)
