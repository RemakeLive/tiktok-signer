#!/usr/bin/env python3
"""Generate the compact TSV schema registry consumed by the Blood dynamic decoder.

Input is the v3 FileDescriptorSet produced by `cargo build -p ttl-live-proto`.
The format is line-oriented and contains only protobuf identifiers, so no escaping
is needed:
  M<TAB>message.full.Name<TAB>map_entry(0|1)
  F<TAB>message.full.Name<TAB>number<TAB>name<TAB>json_name<TAB>wire_kind<TAB>logical_kind<TAB>type_name<TAB>cardinality<TAB>is_map<TAB>oneof_name|-<TAB>oneof_index|-1<TAB>deprecated(0|1)
  E<TAB>enum.full.Name<TAB>number<TAB>value_name
"""
import sys
from pathlib import Path

DOUBLE,FLOAT,INT64,UINT64,INT32,FIXED64,FIXED32,BOOL,STRING,GROUP,MESSAGE,BYTES,UINT32,ENUM,SFIXED32,SFIXED64,SINT32,SINT64 = range(1,19)
LABELS={1:'optional',2:'required',3:'repeated'}
VALUE_KIND={
 DOUBLE:'double',FLOAT:'float',INT64:'int64',UINT64:'uint64',INT32:'int32',FIXED64:'fixed64',FIXED32:'fixed32',BOOL:'bool',STRING:'string',GROUP:'message',MESSAGE:'message',BYTES:'bytes',UINT32:'uint32',ENUM:'enum',SFIXED32:'sfixed32',SFIXED64:'sfixed64',SINT32:'sint32',SINT64:'sint64'
}
def wire_kind(t):
    if t in (DOUBLE,FIXED64,SFIXED64): return 'fixed64'
    if t in (FLOAT,FIXED32,SFIXED32): return 'fixed32'
    if t==STRING: return 'string'
    if t==BYTES: return 'bytes'
    if t in (GROUP,MESSAGE): return 'message'
    return 'varint'

def read_varint(data,i):
    v=0; shift=0
    while True:
        if i>=len(data) or shift>=70: raise ValueError('bad varint')
        b=data[i]; i+=1
        v |= (b&0x7f)<<shift
        if b<128: return v,i
        shift += 7

def fields(data):
    i=0
    while i<len(data):
        key,i=read_varint(data,i); n=key>>3; wt=key&7
        if wt==0:
            v,i=read_varint(data,i)
        elif wt==1:
            v=data[i:i+8]; i+=8
        elif wt==2:
            ln,i=read_varint(data,i); v=data[i:i+ln]
            if len(v)!=ln: raise ValueError('truncated bytes')
            i+=ln
        elif wt==5:
            v=data[i:i+4]; i+=4
        else: raise ValueError(f'unsupported wire type {wt}')
        yield n,wt,v

def first(data,num,default=None):
    for n,w,v in fields(data):
        if n==num: return v
    return default

def all_fields(data,num):
    return [v for n,w,v in fields(data) if n==num]

def text(v):
    return bytes(v).decode('utf-8') if v is not None else ''

def boolean_msg(data,num):
    v=first(data,num)
    return bool(v) if v is not None else False

def i32(v):
    v &= 0xffffffff
    return v-0x100000000 if v&0x80000000 else v

def type_name(v):
    return text(v).lstrip('.')

def parse_field(data):
    name=text(first(data,1)); number=first(data,3,0); label=first(data,4,1); typ=first(data,5,0)
    tname=type_name(first(data,6,b'')) if typ in (GROUP,MESSAGE,ENUM) else ''
    json_name=text(first(data,10)) or name
    oneof_index=first(data,9)
    options=first(data,8,b'')
    deprecated=boolean_msg(options,3) if options else False
    return {
        'name':name,'number':number,'label':label,'type':typ,'type_name':tname,
        'json_name':json_name,'oneof_index':oneof_index,'deprecated':deprecated,
    }

def parse_enum(data):
    vals=[]
    for value in all_fields(data,2):
        vals.append((i32(first(value,2,0)),text(first(value,1))))
    return text(first(data,1)), vals

def oneof_names(data):
    return [text(first(o,1)) for o in all_fields(data,8)]

def collect_message(data,prefix,out,enums):
    short=text(first(data,1)); name=f'{prefix}.{short}' if prefix else short
    oneofs=oneof_names(data)
    fs=[]
    for fdata in all_fields(data,2):
        f=parse_field(fdata)
        idx=f.pop('oneof_index')
        f['oneof_name']=oneofs[idx] if idx is not None and idx < len(oneofs) else ''
        f['oneof_index']=idx if idx is not None else -1
        fs.append(f)
    options=first(data,7,b'')
    map_entry=boolean_msg(options,7) if options else False
    out.append((name,fs,map_entry))
    for enum in all_fields(data,4):
        ename,vals=parse_enum(enum)
        enums.append((f'{name}.{ename}',vals))
    for child in all_fields(data,3):
        collect_message(child,name,out,enums)

def generate(descriptor_path,out_path):
    data=Path(descriptor_path).read_bytes()
    messages=[]; enums=[]
    for filedata in all_fields(data,1):
        package=text(first(filedata,2))
        for enum in all_fields(filedata,5):
            ename,vals=parse_enum(enum)
            enums.append((f'{package}.{ename}' if package else ename,vals))
        for msg in all_fields(filedata,4):
            collect_message(msg,package,messages,enums)
    map_entry_names={name for name,_,is_entry in messages if is_entry}
    lines=[]
    for name,fs,map_entry in messages:
        lines.append(f'M\t{name}\t{1 if map_entry else 0}')
        for f in fs:
            logical=VALUE_KIND[f['type']]
            lines.append('\t'.join([
                'F',name,str(f['number']),f['name'],f['json_name'],wire_kind(f['type']),logical,
                f['type_name'],LABELS.get(f['label'],'optional'),'1' if f['type'] in (GROUP,MESSAGE) and f['type_name'] in map_entry_names else '0',
                f['oneof_name'] or '-',str(f['oneof_index']),'1' if f['deprecated'] else '0'
            ]))
    for ename,vals in enums:
        for number,value_name in vals:
            lines.append(f'E\t{ename}\t{number}\t{value_name}')
    Path(out_path).write_text('\n'.join(lines)+'\n')
    method_count=sum(1 for name,_,_ in messages if name.rsplit('.',1)[-1].startswith('Webcast'))
    print(f'messages={len(messages)} methods={method_count} enums={len(enums)} lines={len(lines)}')

if __name__=='__main__':
    if len(sys.argv)!=3:
        print('usage: generate_schema_registry.py v3_descriptor.bin schema_registry.tsv',file=sys.stderr)
        sys.exit(2)
    generate(sys.argv[1],sys.argv[2])
