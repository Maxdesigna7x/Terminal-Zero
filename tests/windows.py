"""Exercise a real Zero window in zero-desktop's private Mutter session."""
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile
import time
from gi.repository import Gio, GLib

service = "org.gnome.Mutter.RemoteDesktop"


def test_window(exe, minimize=False, interactive=False):
    # Never synthesize input on the user's desktop.
    display = os.environ.get("WAYLAND_DISPLAY", "")
    config = Path(os.environ.get("XDG_CONFIG_HOME", ".")).resolve()
    if not (display.startswith("zero-pair-") and config == Path.home()
            and config == Path(os.environ["XDG_RUNTIME_DIR"]) and "WAYLAND_SOCKET" not in os.environ):
        raise RuntimeError("Run with zero-desktop")
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    owner, = bus.call_sync("org.freedesktop.DBus","/org/freedesktop/DBus",
        "org.freedesktop.DBus","GetConnectionUnixProcessID",GLib.Variant("(s)",(service,)),
        None,0,3000,None).unpack()
    cmd = Path(f"/proc/{owner}/cmdline").read_bytes().split(b"\0")
    if b"--headless" not in cmd or display.encode() not in cmd:
        raise RuntimeError("Unexpected Mutter session")

    def call(path, iface, method, signature="()", *args):
        return bus.call_sync(service,path,iface,method,GLib.Variant(signature,args),
                             None,0,3000,None).unpack()

    session, = call("/org/gnome/Mutter/RemoteDesktop", service, "CreateSession")

    def send(method, signature="()", *args):
        return call(session,service+".Session",method,signature,*args)

    def key(code, down):
        send("NotifyKeyboardKeycode","(ub)",code,down)

    def press(code):
        key(code,True)
        key(code,False)

    def move(dx,dy):
        send("NotifyPointerMotionRelative","(dd)",dx,dy)

    def button(down):
        send("NotifyPointerButton","(ib)",272,down)

    send("Start")
    try:
        # Create virtual devices before the client binds its seat.
        press(42)
        if display.startswith("zero-pair-gnome-"):
            press(1)
            time.sleep(.5)
        # Avoid activating the top-left overview hot corner in GNOME Shell.
        corner = 1 if display.startswith("zero-pair-gnome-") else -1
        move(3000*corner,3000*corner)
        time.sleep(.15)
        with tempfile.TemporaryDirectory(dir=config) as tmp:
            log=Path(tmp)/"client.log"
            with log.open("wb") as out:
                workload='cd "$HOME"; trap "stty size >> sizes" WINCH; stty size > sizes; for i in {1..10000}; do echo "línea $i"; done; while :; do echo "$SECONDS"; sleep .06; done'
                if interactive:
                    workload='cd "$HOME"; top -d 0.2; echo ok > top-finished; exec bash --norc'
                proc=sp.Popen([exe,"-e","bash","-c",workload],env=dict(os.environ,WAYLAND_DEBUG="client"),stderr=out)
            try:
                def trace():
                    s=log.read_text(errors="replace")
                    if proc.poll() is not None:
                        raise AssertionError(f"Zero exited {proc.returncode}\n{s[-900:]}")
                    return s

                def wait(pattern,mark=0):
                    until=time.monotonic()+3
                    while time.monotonic()<until:
                        s=trace()[mark:]
                        if match:=re.search(pattern,s):
                            return match
                        time.sleep(.015)
                    raise AssertionError(f"Waiting for {pattern}\n{trace()[-1200:]}")

                buffers=r'create_buffer\(wl_buffer@\d+, 0, (\d+), (\d+),'
                commit=r'wl_surface@\d+\.commit\('
                wait(buffers)
                if display.startswith("zero-pair-gnome-"):
                    time.sleep(.5)
                    press(1)
                    time.sleep(.4)
                    key(56,True)
                    press(15)
                    time.sleep(.16)
                    key(56,False)
                    time.sleep(.4)
                wait(r'wl_keyboard@\d+\.enter')
                time.sleep(.15)

                def size():
                    return tuple(map(int,re.findall(buffers,trace())[-1]))

                def point(x,y):
                    # Absolute position relative to the window, even if Mutter moved it.
                    move(3000*corner,3000*corner)
                    time.sleep(.04)
                    mark=len(trace())
                    move(-640*corner,-400*corner)
                    pos=wait(r'wl_pointer@\d+\.(?:enter|motion), \(\d+,(?: wl_surface@\d+,)? ([\d.]+), ([\d.]+)',mark)
                    move(x-float(pos[1]),y-float(pos[2]))
                    time.sleep(.065)

                def click(x,y):
                    point(x,y)
                    mark=len(trace())
                    button(True)
                    button(False)
                    wait(r'wl_pointer@\d+\.button, .*272, 1',mark)
                    time.sleep(.09)
                    return mark

                if minimize:
                    w,h=size()
                    point(230,26)
                    mark=len(trace())
                    button(True)
                    try:
                        wait(r'xdg_toplevel@\d+\.move\(',mark)
                        move(16,12)
                        time.sleep(.08)
                    finally:
                        button(False)
                    time.sleep(.18)
                    mark=click(w-79,19)
                    wait(r'xdg_toplevel@\d+\.set_minimized\(',mark)
                    wait(r'wl_keyboard@\d+\.leave',mark)
                    print("OK · mover y minimizar en Mutter")
                    if not display.startswith("zero-pair-gnome-"):
                        return
                    time.sleep(.35)
                    key(56,True)
                    press(15)
                    time.sleep(.14)
                    key(56,False)
                    focus=wait(r'wl_keyboard@\d+\.enter',mark)
                    wait(commit,mark+focus.end())
                    print("OK · recuperar la ventana y volver a pintar")
                    return

                def drag(dx,dy,left=False,top=False):
                    w,h=size()
                    point((2 if left else w-2) if dx else w//2,(2 if top else h-2) if dy else h//2)
                    mark=len(trace())
                    button(True)
                    wait(r'xdg_toplevel@\d+\.resize\(',mark)
                    try:
                        for _ in range(25):
                            move(dx,dy)
                            time.sleep(.008)
                    finally:
                        button(False)
                    time.sleep(.2)
                    after=size()
                    changes=len(re.findall(buffers,trace()[mark:]))
                    assert changes>=3 and (after[0]-w)*dx*(-1 if left else 1)+(after[1]-h)*dy*(-1 if top else 1)>0,(w,h,after,changes)
                    print(f"{w} × {h} → {after[0]} × {after[1]} · {changes} búferes",flush=True)


                if interactive:
                    drag(-5,-4)
                    drag(5,4)
                    # Double click a free area of the title bar twice.
                    for target in [(1280,800),(820,559)]:
                        point(350,20)
                        mark=len(trace())
                        for _ in range(2):
                            button(True)
                            time.sleep(.04)
                            button(False)
                            time.sleep(.06)
                        wait(buffers,mark)
                        time.sleep(.25)
                        assert size()==target,(size(),target)
                    press(16)
                    time.sleep(.3)
                    assert (config/'top-finished').read_text().strip()=='ok'
                    def children():
                        return Path(f"/proc/{proc.pid}/task/{proc.pid}/children").read_text().split()
                    click(23,18)
                    time.sleep(.2)
                    assert len(children())==2,children()
                    click(71,19)
                    point(72,18)
                    for down in (True,False):send("NotifyPointerButton","(ib)",274,down)
                    time.sleep(.24)
                    assert len(children())==1,children()
                    key(29,True)
                    press(32)
                    key(29,False)
                    assert proc.wait(3)==0
                    print("OK · top, doble clic, botón +, selección y cierre central, Ctrl+D")
                    return

                for _ in range(2):
                    for a,b in [(1,1),(1,0),(0,1),(-1,0),(0,-1),(-1,1),(1,-1),(-1,-1)]:
                        drag(-4*a,-4*b,a<0,b<0)
                        drag(4*a,4*b,a<0,b<0)
                def chord(k):
                    key(29,True)
                    press(k)
                    key(29,False)
                    time.sleep(.12)
                chord(20)
                for k in [13,13,12,11,15]: chord(k)
                drag(-4,-3)
                restored=size()
                for target in [(1280,800),restored]*3:
                    w,h=size()
                    mark=click(w-51,19)
                    wait(buffers,mark)
                    time.sleep(.2)
                    assert size()==target,(size(),target)
                sizes=(config/'sizes').read_text().splitlines()
                assert len(set(sizes))>=10,sizes
                print("PTY sizes",len(set(sizes)))
                chord(15)
                chord(17)
                mark=len(trace())
                wait(commit,mark)
                point(size()[0]-23,19)
                button(True)
                button(False)
                assert proc.wait(3)==0
                print("OK · 8 direcciones, pestañas, zoom, maximizar, restaurar y cerrar")
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()
    finally:
        send("Stop")

if __name__=="__main__":
    exe=sys.argv[1] if len(sys.argv)>1 else "target/release/terminal-zero"
    if "--extras" in sys.argv:
        test_window(exe, interactive=True)
    elif "--min" in sys.argv:
        test_window(exe, minimize=True)
    else:
        test_window(exe)
        test_window(exe, interactive=True)
        test_window(exe, minimize=True)
