"""Only against the private test compositor and bus created by zero-desktop."""
import os,time,subprocess as sp,sys
from pathlib import Path
from gi.repository import Gio,GLib
assert os.environ['WAYLAND_DISPLAY'].startswith('zero-pair-') and os.environ['HOME']==os.environ['XDG_RUNTIME_DIR']
bus=Gio.bus_get_sync(Gio.BusType.SESSION,None)
name='org.gnome.Mutter.RemoteDesktop'
path='/org/gnome/Mutter/RemoteDesktop'
def call(path,iface,method,args=None):
    return bus.call_sync(name,path,iface,method,args,None,Gio.DBusCallFlags.NONE,3000,None).unpack()
session,=call(path,name,'CreateSession')
if 'info' in sys.argv:
    print(call(session,'org.freedesktop.DBus.Introspectable','Introspect')[0])
    sys.exit()
def send(keys):
    for d,codes in [(True,keys),(False,keys[::-1])]:
        for code in codes:call(session,name+'.Session','NotifyKeyboardKeycode',GLib.Variant('(ub)',(code,d)))
    time.sleep(.09)
call(session,name+'.Session','Start')
send([42]) # Attach the first virtual keyboard before the client opens.
cwd=Path(os.environ['HOME'])/'prueba ñ espacio'
cwd.mkdir()
exe=Path(__file__).parent.resolve().parent/'target/release/terminal-zero'
def wait(cond):
    for _ in range(80):
        if cond():return
        time.sleep(.04)
    raise AssertionError(cond)
def children():
    return {int(pid) for pid in Path(f'/proc/{p.pid}/task/{p.pid}/children').read_text().split()}
sp.run([exe,'--working-directory='+str(cwd),'--execute','sh','-c','printf "%s|%s" "$PWD" "$1" > out','sh','ó ♥'],timeout=4,check=True)
assert (cwd/'out').read_text()==str(cwd)+'|ó ♥'
with sp.Popen([exe,'-d',cwd,'-e','sleep','30'],env=dict(os.environ,SHELL='/bin/sh',ENV='/dev/null')) as p:
    try:
        time.sleep(.42)
        initial=children()
        assert len(initial)==1
        send([29,20])
        wait(lambda:len(children())==2)
        second,=children()-initial
        assert Path(f'/proc/{second}/cwd').resolve()==cwd
        # Real typed characters using the compositor keymap.
        for k in (20,24,22,46,35,57,45,28):send([k]) # touch x
        wait(lambda:(cwd/'x').is_file())
        # The clipboard and input devices exist only in this private Mutter session.
        def paste(command):
            sp.run(['wl-copy','--type','text/plain;charset=utf-8'],text=True,input=command,timeout=3,check=True)
            time.sleep(.2)
            send([29,47])
            send([28])
        paste('touch pegado')
        wait(lambda:(cwd/'pegado').is_file())
        paste('sleep 20')
        children2=Path(f'/proc/{second}/task/{second}/children')
        wait(lambda:children2.read_text().strip())
        send([29,16])
        wait(lambda:not children2.read_text().strip())
        send([29,20])
        wait(lambda:len(children())==3)
        third,=children()-initial-{second}
        send([56,3])
        send([29,17])
        wait(lambda:children()==initial|{third})
        for combo in [[29,13],[29,12],[29,11],[29,15],[29,42,15],[56,2],[29,17]]:send(combo)
        wait(lambda:children()=={third})
        send([29,17])
        assert p.wait(timeout=3)==0
    finally:
        if p.poll() is None:p.terminate()
# A second client exposes its surface-relative pointer coordinates on stderr.
# Position the simulated pointer over a known line and test copying exact UTF-8.
def pointer(method,signature,values):
    call(session,name+'.Session',method,GLib.Variant(signature,values))
    time.sleep(.09)
def move(dx,dy):pointer("NotifyPointerMotionRelative","(dd)",(float(dx),float(dy)))
move(-3000,-3000)
move(640,400)
trace=cwd/'events'
with trace.open('w') as log,sp.Popen([exe,'-e','sh','-c','printf "café!"; sleep 10'],env=dict(os.environ,WAYLAND_DEBUG="client"),stderr=log) as p:
    try:
        time.sleep(.5)
        def position():
            lines=[s for s in trace.read_text().splitlines() if 'wl_pointer@' in s and ('.enter,' in s or '.motion,' in s)]
            assert lines,trace.read_text()[-1000:]
            return [float(x) for x in lines[-1].split('(')[-1].rstrip(')').split(',')[-2:]]
        def goto(x,y):
            for _ in range(4):
                a,b=position()
                if abs(a-x)<2 and abs(b-y)<2:return
                move(x-a,y-b)
            assert False,position()
        move(4,2)
        goto(16,55)
        pointer('NotifyPointerButton','(ib)',(272,True))
        goto(52,55)
        pointer('NotifyPointerButton','(ib)',(272,False))
        send([29,46])
        got=sp.check_output(['wl-paste','--no-newline'],timeout=3).decode()
        assert got=='café!',repr(got)
        print('OK selección con ratón y copia UTF-8')
    finally:
        if p.poll() is None:p.terminate()
call(session,name+'.Session','Stop')
print('OK PTY, directorio UTF-8, escritura real, pegado, Ctrl+Q, 3 pestañas, navegación, zoom y cierre')
