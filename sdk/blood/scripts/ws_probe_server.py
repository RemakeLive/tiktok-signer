import base64, hashlib, json, socket, struct, sys

from pathlib import Path
FIXTURE=json.load(open(Path(__file__).resolve().parents[3] / 'fixtures/events/transport-parity.json'))
GUID='258EAFA5-E914-47DA-95CA-C5AB0DC85B11'

def varint(v):
    out=bytearray()
    while True:
        b=v&0x7f; v >>= 7
        if v: out.append(b|0x80)
        else:
            out.append(b); return bytes(out)

def read_varint(data,i):
    v=0; shift=0
    while True:
        b=data[i]; i+=1
        v |= (b&0x7f)<<shift
        if b<128: return v,i
        shift += 7

def fields(data):
    i=0
    while i<len(data):
        key,i=read_varint(data,i); n=key>>3; wt=key&7
        if wt==0:
            v,i=read_varint(data,i); yield n,wt,v
        elif wt==2:
            ln,i=read_varint(data,i); v=data[i:i+ln]; i+=ln; yield n,wt,v
        elif wt==5:
            v=data[i:i+4]; i+=4; yield n,wt,v
        elif wt==1:
            v=data[i:i+8]; i+=8; yield n,wt,v
        else: raise ValueError(wt)

def field_bytes(n, payload):
    return varint((n<<3)|2)+varint(len(payload))+payload

def field_varint(n, v):
    return varint((n<<3)|0)+varint(v)

def rewire_incoming_need_ack():
    raw=bytes.fromhex(FIXTURE['incoming'])
    rebuilt=bytearray(); payload=None
    for n,wt,v in fields(raw):
        if n==8 and wt==2:
            payload=bytes(v)+field_varint(9,1)
            rebuilt += field_bytes(8,payload)
        elif wt==2: rebuilt += field_bytes(n,v)
        elif wt==0: rebuilt += field_varint(n,v)
        else: raise ValueError('unexpected wire')
    return bytes(rebuilt), payload

def recv_exact(conn,n):
    out=b''
    while len(out)<n:
        part=conn.recv(n-len(out))
        if not part: raise EOFError('eof')
        out+=part
    return out

def read_ws_frame(conn):
    h=recv_exact(conn,2)
    fin=h[0]&0x80; op=h[0]&15; masked=h[1]&0x80; ln=h[1]&0x7f
    if ln==126: ln=struct.unpack('!H',recv_exact(conn,2))[0]
    elif ln==127: ln=struct.unpack('!Q',recv_exact(conn,8))[0]
    mask=recv_exact(conn,4) if masked else b''
    payload=recv_exact(conn,ln)
    if masked: payload=bytes(b ^ mask[i%4] for i,b in enumerate(payload))
    return fin,op,payload

def send_ws_binary(conn,payload):
    ln=len(payload)
    if ln<126: h=bytes([0x82,ln])
    elif ln<65536: h=bytes([0x82,126])+struct.pack('!H',ln)
    else: h=bytes([0x82,127])+struct.pack('!Q',ln)
    conn.sendall(h+payload)

def summarize_frame(raw):
    out={}
    for n,wt,v in fields(raw):
        if wt==2:
            try: out[n]=bytes(v).decode('utf-8')
            except Exception: out[n]='bytes:'+str(len(v))
        else: out[n]=v
    return out

srv=socket.socket(); srv.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
srv.bind(('127.0.0.1',18081)); srv.listen(1)
print('ready',flush=True)
conn,_=srv.accept()
req=b''
while b'\r\n\r\n' not in req: req += conn.recv(4096)
head=req.decode('latin1').split('\r\n')
headers={}
for line in head[1:]:
    if ':' in line:
        k,v=line.split(':',1); headers[k.lower()]=v.strip()
if 'cookie' not in headers or 'user-agent' not in headers or headers.get('origin')!='https://www.tiktok.com':
    print('missing required headers',flush=True); sys.exit(2)
accept=base64.b64encode(hashlib.sha1((headers['sec-websocket-key']+GUID).encode()).digest()).decode()
conn.sendall((f'HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n').encode())

fin,op,enter=read_ws_frame(conn)
expected=bytes.fromhex(FIXTURE['enter'])
if op!=2 or enter!=expected:
    print('enter mismatch op=%s len=%s expected=%s'%(op,len(enter),len(expected)),flush=True); sys.exit(3)
print('enter ok',flush=True)
incoming,_payload=rewire_incoming_need_ack()
send_ws_binary(conn,incoming)
fin,op,ack=read_ws_frame(conn)
if op!=2:
    print('ack missing op=%s'%op,flush=True); sys.exit(4)
meta=summarize_frame(ack)
# Outer field 7 is payload_type and field 8 is binary payload.
if meta.get(7)!='ack' or not isinstance(meta.get(8),str):
    pass
ack_payload=None
for n,wt,v in fields(ack):
    if n==8 and wt==2: ack_payload=bytes(v)
if meta.get(7)!='ack' or ack_payload is None or len(ack_payload)==0:
    print('bad ack '+repr(meta),flush=True); sys.exit(5)
print('ack ok len=%d'%len(ack_payload),flush=True)
# Respond to close if the client sends one, then finish.
conn.settimeout(2)
try:
    fin,op,payload=read_ws_frame(conn)
    if op==8: conn.sendall(bytes([0x88,0])+payload)
except Exception:
    pass
conn.close(); srv.close()
print('server done',flush=True)
