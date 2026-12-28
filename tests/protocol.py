"""Deterministic resize/IO regression test using a private Wayland socket pair.

Only the global objects used by the window are advertised. No desktop, physical
input or access to the user's compositor is needed.
"""
from array import array
import os
import socket
import struct
import subprocess as sp
import sys
import tempfile
import time


def u(*args):
    return struct.pack("="+"I"*len(args),*args)


def event(obj, op, data=b""):
    return struct.pack("=IHH", obj,op,8+len(data)) + data


def string(s):
    value=s.encode()+b"\0"
    return u(len(value))+value.ljust((len(value)+3)&~3,b"\0")


def messages(sock):
    data=bytearray()
    while True:
        block,control,flags,_=sock.recvmsg(65536,socket.CMSG_SPACE(128))
        for level,kind,raw in control:
            if level==socket.SOL_SOCKET and kind==socket.SCM_RIGHTS:
                fds=array("i")
                fds.frombytes(raw)
                for fd in fds:
                    os.close(fd)
        assert not flags & socket.MSG_CTRUNC
        if not block:
            raise RuntimeError("Zero closed the socket before the test ended")
        data.extend(block)
        while len(data)>=8:
            obj,op,n=struct.unpack_from("=IHH",data)
            assert n>=8 and n%4==0
            if len(data)<n:
                break
            yield obj,op,struct.unpack_from("="+"I"*((n-8)//4),data,8)
            del data[:n]


def session(sock, disconnect):
    send=sock.sendall
    delete=lambda obj: event(1,1,u(obj))
    done=lambda obj: event(obj,0,u(123))+delete(obj)
    globals_={1:("wl_compositor",6),2:("wl_shm",1),3:("xdg_wm_base",6)}
    ids={1:"display"}
    pools={}
    buffers={}
    pending=[]
    stream=messages(sock)
    sizes=[(1200,900,1),(835,602,1),(1024,760,2),(950,700,1),(1400,960,1)]*4
    ack=0
    idx=0
    outstanding=set()
    held=None
    callback=attached=None

    def configure(serial):
        w,h,k=sizes[serial-1]
        return (event(surface,2,u(k))+event(top,0,u(w,h,0))
                +event(xdg,0,u(serial)))

    for obj,op,a in stream:
        name=ids[obj]
        if name=="display" and op==1:
            ids[a[0]]="registry"
            send(b"".join(event(a[0],0,u(i)+string(kind)+u(v))
                          for i,(kind,v) in globals_.items()))
        elif name=="display" and op==0:
            send(done(a[0]))
        elif name=="registry":
            ids[a[-1]]=globals_[a[0]][0]
            if a[0]==3:
                shell=a[-1]
        elif name=="wl_compositor" and op==0:
            surface=a[0]
            ids[surface]="surface"
        elif name=="xdg_wm_base" and op==2:
            xdg=a[0]
            ids[xdg]="xdg"
        elif name=="xdg_wm_base" and op==3:
            outstanding.remove(a[0])
            if not outstanding and idx==len(sizes):
                if not disconnect:
                    send(event(top,1))
                return
        elif name=="xdg" and op==1:
            top=a[0]
            ids[top]="top"
        elif name=="xdg" and op==4:
            ack=a[0]
        elif name=="wl_shm" and op==0:
            ids[a[0]]="pool"
            pools[a[0]]=a[1]
        elif name=="pool" and op==0:
            buf,offset,w,h,stride,_=a
            assert stride==4*w and offset+h*stride<=pools[obj]
            ids[buf]="buffer"
            buffers[buf]=(w,h)
        elif (name=="pool" and op==1) or (name=="buffer" and op==0):
            if name=="buffer":
                assert obj!=held, "Buffer destroyed before late release"
            pending.append(delete(obj))
        elif name=="surface" and op==8:
            scale=a[0]
        elif name=="surface" and op==1:
            attached=a[0]
        elif name=="surface" and op==3:
            callback=a[0]
        elif name=="surface" and op==6:
            if attached is None:
                send(configure(1))
                continue
            idx+=1
            w,h,k=sizes[idx-1]
            assert held!=attached, "Buffer reused before release"
            assert ack==idx and scale==k and buffers[attached]==(w*k,h*k)
            # Deliver only bookkeeping messages, without a dispatchable event.
            if pending:
                send(b"".join(pending))
                pending.clear()
                time.sleep(.01)
            if idx<len(sizes):
                packet=configure(idx+1)
                if idx==1:
                    # Split a valid event inside its header. A readable socket
                    # does not imply that a whole Wayland message is available.
                    send(packet[:4])
                    time.sleep(.02)
                    packet=packet[4:]
                # A callback may precede release. Keep one slot busy through
                # the next resize, forcing a second slot without reusing it.
                release=b""
                if held is not None:
                    release=event(held,0)
                    held=None
                if idx%5==2:
                    held=attached
                else:
                    release+=event(attached,0)
                # Coalesce two configures. Only the newest should be painted.
                if idx%5==4:
                    packet=event(top,0,u(960,680,0))+event(xdg,0,u(500+idx))+packet
                send(packet+release+done(callback))
            else:
                # Stop reading the client's replies temporarily. With the tiny
                # send buffer, flush must wait for POLLOUT and deliver all pongs.
                for serial in range(100,140):
                    outstanding.add(serial)
                    send(event(shell,0,u(serial)))
                    time.sleep(.003)
            attached=callback=None


def test(exe,disconnect=False):
    with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryFile() as log:
        host,child=socket.socketpair()
        with host,child:
            host.settimeout(4)
            child.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024)
            env=dict(os.environ,SHELL="/bin/sleep",WAYLAND_SOCKET=str(child.fileno()),XDG_CONFIG_HOME=tmp)
            env.pop("WAYLAND_DISPLAY",None)
            env.pop("WAYLAND_DEBUG",None)
            proc=sp.Popen([exe,"-e","sleep","15"],env=env,pass_fds=[child.fileno()],stderr=log)
            child.close()
            try:
                session(host,disconnect)
                if disconnect:
                    host.close()
                status=proc.wait(3)
                assert (status==1 if disconnect else status==0),status
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()
                log.seek(0)
                err=log.read().decode(errors="replace")
                if err and not disconnect:
                    print(err,file=sys.stderr)
            if disconnect:
                assert ("BrokenPipe" in err or "ConnectionReset" in err) and "WouldBlock" not in err,err
            else:
                assert "WouldBlock" not in err
        print("OK · 20 tamaños y escalas, mensajes parciales, 40 respuestas y",
              "desconexión detectada" if disconnect else "cierre normal")


if __name__=="__main__":
    exe=sys.argv[1] if len(sys.argv)>1 else "target/release/terminal-zero"
    test(exe)
    test(exe,True)
