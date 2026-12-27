# Where do the threads of a process wait? Reads only; each thread is paused for a moment.
import ctypes as C, sys
from ctypes import wintypes as W
k=C.WinDLL('kernel32',use_last_error=True); d=C.WinDLL('dbghelp',use_last_error=True)
pid=int(sys.argv[1]); P=C.c_void_p; U=C.c_uint64
k.OpenProcess.restype=P; k.OpenThread.restype=P; k.CreateToolhelp32Snapshot.restype=P
for f in (k.CloseHandle,k.SuspendThread,k.ResumeThread): f.argtypes=[P]
k.GetThreadContext.argtypes=[P,P]
class TE(C.Structure): _fields_=[('n',W.DWORD),('u',W.DWORD),('tid',W.DWORD),('pid',W.DWORD),('b',W.LONG),('d',W.LONG),('f',W.DWORD)]
k.Thread32First.argtypes=k.Thread32Next.argtypes=[P,C.POINTER(TE)]
class AD(C.Structure): _fields_=[('off',U),('seg',W.WORD),('mode',C.c_int)]
class SF(C.Structure): _fields_=[('pc',AD),('ret',AD),('fr',AD),('st',AD),('bs',AD),('ft',P),('par',U*4),('far',W.BOOL),('virt',W.BOOL),('res',U*3),('kd',C.c_byte*200)]
class SI(C.Structure): _fields_=[('size',W.ULONG),('ti',W.ULONG),('r',U*2),('ix',W.ULONG),('sz',W.ULONG),('mb',U),('fl',W.ULONG),('val',U),('addr',U),('reg',W.ULONG),('sc',W.ULONG),('tag',W.ULONG),('nl',W.ULONG),('ml',W.ULONG),('name',C.c_char*512)]
h=k.OpenProcess(0x0400|0x0010,False,pid)
d.SymSetOptions(0x2|0x4|0x10)
d.SymInitialize.argtypes=[P,C.c_char_p,W.BOOL]
if not h or not d.SymInitialize(h,b'C:\\Windows\\System32',True): sys.exit(f'cannot read: {C.get_last_error()}')
d.SymFromAddr.argtypes=[P,U,C.POINTER(U),C.POINTER(SI)]; d.SymGetModuleBase64.argtypes=[P,U]; d.SymGetModuleBase64.restype=U
d.StackWalk64.argtypes=[W.DWORD,P,P,C.POINTER(SF),P,P,P,P,P]
psapi=C.WinDLL('psapi'); psapi.GetModuleFileNameExW.argtypes=[P,P,C.c_wchar_p,W.DWORD]
fa=C.cast(d.SymFunctionTableAccess64,P); mb=C.cast(d.SymGetModuleBase64,P)
s=k.CreateToolhelp32Snapshot(4,0); t=TE(); t.n=C.sizeof(TE); ok=k.Thread32First(s,C.byref(t)); tids=[]
while ok:
    if t.pid==pid: tids.append(t.tid)
    ok=k.Thread32Next(s,C.byref(t))
for tid in tids:
    th=k.OpenThread(0x0002|0x0008|0x0040,False,tid)
    print('thread',tid)
    if not th: print('  no access'); continue
    raw=C.create_string_buffer(1232+16); a=(C.addressof(raw)+15)&~15
    C.c_uint32.from_address(a+0x30).value=0x10000B
    k.SuspendThread(th)
    try:
        if not k.GetThreadContext(th,a): print('  no context',C.get_last_error()); continue
        f=SF(); f.pc.off=U.from_address(a+0xF8).value; f.st.off=U.from_address(a+0x98).value; f.fr.off=U.from_address(a+0xA0).value
        for x in (f.pc,f.st,f.fr): x.mode=3
        for _ in range(60):
            if not d.StackWalk64(0x8664,h,th,C.byref(f),a,None,fa,mb,None) or not f.pc.off: break
            b=d.SymGetModuleBase64(h,f.pc.off); n=C.create_unicode_buffer(260); psapi.GetModuleFileNameExW(h,b,n,260)
            si=SI(); si.size=88; si.ml=500; off=U(); r=d.SymFromAddr(h,f.pc.off,C.byref(off),C.byref(si))
            print(f"  {n.value.split(chr(92))[-1]}+{f.pc.off-b:#x} {si.name.decode() if r else '?'}+{off.value:#x}")
    finally: k.ResumeThread(th); k.CloseHandle(th)
