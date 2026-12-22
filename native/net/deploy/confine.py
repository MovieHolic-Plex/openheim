#!/usr/bin/python3 -I
"""confine.py PORT WRITABLE_DIR READABLE_DIR PROGRAM [ARGS...]

Runs a program that may listen on PORT, write below WRITABLE_DIR and read READABLE_DIR and the system's libraries.
Nothing else: no other files, and no connections to anything. Uses Landlock, so it needs Linux 6.7 but no root.
The server is built from code that strangers proposed; this script is installed by hand and never updated by a merge.
"""
import ctypes, os, struct, sys

CREATE, ADD, RESTRICT = 444, 445, 446
PATH, NET = 1, 2
EXECUTE, READ_FILE, READ_DIR = 1, 4, 8
EVERYTHING = (1 << 15) - 1
# Write, read, list, remove, make folders and plain files, rename, truncate. No links, sockets or devices.
KEEP_FILES = sum(1 << n for n in (1, 2, 3, 4, 5, 7, 8, 13, 14))
BIND, CONNECT = 1, 2
NO_NEW_PRIVS = 38

libc = ctypes.CDLL(None, use_errno=True)

def call(number, *args):
    r = libc.syscall(number, *args)
    if r < 0:
        e = ctypes.get_errno()
        sys.exit(f"confine: system call {number}: {os.strerror(e)}")
    return r

port, writable, readable, program = int(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4:]
if call(CREATE, None, ctypes.c_size_t(0), 1) < 4:
    sys.exit("confine: this kernel's Landlock cannot limit the network")
attr = struct.pack("QQ", EVERYTHING, BIND | CONNECT)
rules = call(CREATE, attr, ctypes.c_size_t(len(attr)), 0)

def allow(path, access):
    if os.path.exists(path):
        fd = os.open(path, os.O_PATH | os.O_CLOEXEC)
        if not os.path.isdir(path):
            access &= ~READ_DIR
        call(ADD, rules, PATH, struct.pack("=Qi", access, fd), 0)
        os.close(fd)

for library in ("/usr/lib", "/usr/lib64", "/etc/ld.so.cache"):
    allow(library, EXECUTE | READ_FILE | READ_DIR)
allow(readable, EXECUTE | READ_FILE | READ_DIR)
allow(writable, KEEP_FILES)
call(ADD, rules, NET, struct.pack("QQ", BIND, port), 0)
if libc.prctl(NO_NEW_PRIVS, 1, 0, 0, 0) != 0:
    sys.exit("confine: no_new_privs")
call(RESTRICT, rules, 0)
os.execv(program[0], program)
