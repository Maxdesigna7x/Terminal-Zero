"""Ensure different clients of the same compositor read a full keymap."""
import os,time,subprocess as sp
from pathlib import Path
from gi.repository import Gio, GLib
assert os.environ['WAYLAND_DISPLAY'].startswith('zero-pair-') and os.environ['HOME']==os.environ['XDG_RUNTIME_DIR']
bus=Gio.bus_get_sync(Gio.BusType.SESSION,None)
name='org.gnome.Mutter.RemoteDesktop'
def call(path,iface,method,args=None):
    return bus.call_sync(name,path,iface,method,args,None,Gio.DBusCallFlags.NONE,3000,None).unpack()
session,=call('/org/gnome/Mutter/RemoteDesktop',name,'CreateSession')
def send(code):
    for d in (True,False):call(session,name+'.Session','NotifyKeyboardKeycode',GLib.Variant('(ub)',(code,d)))
    time.sleep(.1)
call(session,name+'.Session','Start')
send(42)
exe=Path(__file__).parent.resolve().parent/'target/release/terminal-zero'
for i in range(3):
    data=Path.home()/str(i)
    with sp.Popen([exe,'-e','sh','-c','stty -icanon min 1; dd bs=1 count=1 of="$1" status=none; sleep 3','sh',data]) as p:
        try:
            time.sleep(.35)
            send(30)
            print('Client',i,data.read_bytes(),flush=True)
            assert data.read_bytes()==b'a'
        finally:
            if p.poll() is None:p.terminate()
call(session,name+'.Session','Stop')
