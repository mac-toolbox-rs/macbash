#!/usr/bin/env python3
"""answer.py PORT ADDRESS...: for ssh's ProxyCommand. Waits for the call of a Mac whose sshd has the setting
"connect ADDRESS:PORT", and gives ssh that connection. ADDRESS is this computer's own; one that it does not have now is
left out. Only calls from this computer itself count, which those of an emulator here are."""
import errno, os, select, socket, sys, time
port = int(sys.argv[1]); end = time.time() + 20; call = None
while call is None:
    ears = []
    try:
        for a in sys.argv[2:]:
            s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            try: s.bind((a, port)); s.listen(1); ears.append(s)
            except OSError as e:
                s.close()
                if e.errno == errno.EADDRINUSE: raise      # another ssh waits there: after it
                if e.errno != errno.EADDRNOTAVAIL: sys.exit(f'{a}: {e}')
        if not ears: sys.exit('This computer has none of the addresses ' + ', '.join(sys.argv[2:]))
        while call is None and time.time() < end:
            for s in select.select(ears, [], [], 1)[0]:
                c, peer = s.accept()
                if peer[0] == c.getsockname()[0]: call = c; break
                c.close()
    except OSError as e:
        if e.errno != errno.EADDRINUSE: raise
        time.sleep(.1)
    finally:
        for s in ears: s.close()
    if call is None and time.time() >= end: sys.exit('No call from the Mac in 20 s. Is it running, with its SSH Server?')
call.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
reading = [0, call]
while call in reading:
    for f in select.select(reading, [], [])[0]:
        if f == 0:
            data = os.read(0, 65536)
            if data: call.sendall(data)
            else: reading.remove(0); call.shutdown(socket.SHUT_WR)
        else:
            try: data = call.recv(65536)
            except ConnectionResetError: data = b''
            if not data: reading.remove(call); break
            while data: data = data[os.write(1, data):]
