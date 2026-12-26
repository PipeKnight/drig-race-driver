"""Stacks of all threads in a small x64 minidump, offline: reads `hang.dmp` that frame_split_smoke.ps1 saves from a stuck game.

The unwind tables come from the program and libraries on this disk, names and lines from the PDBs in
SYMBOL_DIR and from the libraries' export tables (shown as `~name`: only the nearest export). Nothing
is downloaded. The note at the top names files that are another build than the dump's. Rust names stay
mangled. Threads with the same stack are printed once, the busiest first.

usage: py -I tools/dump_stacks.py DUMP.dmp SYMBOL_DIR
"""
import ctypes as C, ctypes.wintypes as W, struct, sys, os, bisect, collections
for k in ('_NT_SYMBOL_PATH','_NT_ALT_SYMBOL_PATH'): os.environ.pop(k,None)
if len(sys.argv)!=3: sys.exit(__doc__)
dmp,symdir=sys.argv[1:]; b=open(dmp,'rb').read()
assert b[:4]==b'MDMP'
n,rva=struct.unpack_from('<II',b,8); S={}
for i in range(n):
    t,size,at=struct.unpack_from('<III',b,rva+12*i); S.setdefault(t,(at,size))
def text(at): l=struct.unpack_from('<I',b,at)[0]; return b[at+4:at+4+l].decode('utf-16le','replace')
mem=[]
def rng(start,size,at): mem.append((start,size,at))
at=S[3][0]; T=[]
for i in range(struct.unpack_from('<I',b,at)[0]):
    tid,sus,pc,pr,teb,start,ms,mr,cs,cr=struct.unpack_from('<IIIIQQIIII',b,at+4+48*i); T.append((tid,cs,cr)); rng(start,ms,mr)
if 5 in S:
    at=S[5][0]
    for i in range(struct.unpack_from('<I',b,at)[0]): s,z,r=struct.unpack_from('<QII',b,at+4+16*i); rng(s,z,r)
M=[]; at=S[4][0]
for i in range(struct.unpack_from('<I',b,at)[0]):
    base,size,ck,tm,nm=struct.unpack_from('<QIIII',b,at+4+108*i); M.append((base,size,text(nm),tm))
names={}
if 24 in S:
    at=S[24][0]
    for i in range(struct.unpack_from('<I',b,at)[0]):
        tid,r=struct.unpack_from('<IQ',b,at+4+12*i); names[tid]=text(r)
times={}
if 17 in S:
    at=S[17][0]; hs,es,ne=struct.unpack_from('<III',b,at)
    for i in range(ne):
        tid,fl,er,ex,ct,et,kt,ut,sa,af=struct.unpack_from('<IIIIQQQQQQ',b,at+hs+es*i); times[tid]=((kt+ut)/1e7,ct)
# code and data of the modules, from their files
class Image:
    def __init__(s,path):
        s.d=open(path,'rb').read(); pe=struct.unpack_from('<I',s.d,60)[0]; ns=struct.unpack_from('<H',s.d,pe+6)[0]; oh=struct.unpack_from('<H',s.d,pe+20)[0]
        s.stamp=struct.unpack_from('<I',s.d,pe+8)[0]
        s.sec=[struct.unpack_from('<IIII',s.d,pe+24+oh+40*i+8) for i in range(ns)]
    def read(s,rva,size):
        if rva<0x1000: return s.d[rva:rva+size]
        for vs,va,rs,rp in s.sec:
            if va<=rva<va+max(vs,rs):
                o=rva-va; x=s.d[rp+o:rp+min(rs,o+size)] if o<rs else b''; return x+bytes(max(0,min(size,vs-o)-len(x)))
        return b''
imgs={}; notes=[]
M.sort()
for base,size,path,tm in M:
    try:
        im=Image(path); imgs[base]=im
        if im.stamp!=tm: notes.append(f'{path}: file on disk is another build')
    except OSError as e: notes.append(f'{path}: {e}')
def read(a,size):
    for s,z,r in mem:
        if s<=a<s+z: return b[r+a-s:r+min(z,a-s+size)]
    i=bisect.bisect_right([m[0] for m in M],a)-1
    if i>=0 and a<M[i][0]+M[i][1] and M[i][0] in imgs: return imgs[M[i][0]].read(a-M[i][0],size)
    return b''
H=C.windll.LoadLibrary('dbghelp.dll'); proc=C.c_void_p(0x44524947)
H.SymSetOptions(0x2|0x10|0x200|0x400|0x80000) # undecorated, lines, no prompts, exact symbols, no critical boxes
H.SymInitializeW.argtypes=[C.c_void_p,W.LPCWSTR,W.BOOL]; assert H.SymInitializeW(proc,symdir,False)
H.SymLoadModuleExW.argtypes=[C.c_void_p,C.c_void_p,W.LPCWSTR,W.LPCWSTR,C.c_uint64,W.DWORD,C.c_void_p,W.DWORD]; H.SymLoadModuleExW.restype=C.c_uint64
for base,size,path,tm in M: H.SymLoadModuleExW(proc,None,path,None,base,size,None,0)
def u(a,f):
    x=read(a,struct.calcsize(f)); return struct.unpack(f,x) if len(x)==struct.calcsize(f) else None
for base,im in imgs.items():
    pe=struct.unpack_from('<I',im.d,60)[0]; dirs=pe+24+112
    r,z=struct.unpack_from('<II',im.d,dirs+8*3); raw=im.read(r,z) if r else b''
    im.pd=[t for t in struct.iter_unpack('<III',raw[:len(raw)//12*12]) if t[0]]; im.pd.sort(); im.keys=[t[0] for t in im.pd]
    im.exports=[]; r,z=struct.unpack_from('<II',im.d,dirs)
    try:
        h=struct.unpack('<IIHHIIIIIII',im.read(r,40)); nn=min(h[7],100000); nf=min(h[6],100000)
        fn=struct.unpack(f'<{nf}I',im.read(h[8],4*nf)); nm=struct.unpack(f'<{nn}I',im.read(h[9],4*nn)); od=struct.unpack(f'<{nn}H',im.read(h[10],2*nn))
        im.exports=sorted((fn[o],im.read(x,200).split(b'\0')[0].decode('latin1')) for x,o in zip(nm,od) if o<nf)
    except struct.error: notes.append(f'{[os.path.basename(m[2]) for m in M if m[0]==base]}: no exports read')
R='rax rcx rdx rbx rsp rbp rsi rdi r8 r9 r10 r11 r12 r13 r14 r15'.split()
def module(a):
    i=bisect.bisect_right([m[0] for m in M],a)-1
    return M[i] if i>=0 and a<M[i][0]+M[i][1] else None
bad=collections.Counter()
def step(rip,g):
    """One frame up: the unwind codes of the function around rip."""
    m=module(rip); im=imgs.get(m[0]) if m else None
    if not im: return None
    rva=rip-m[0]; k=bisect.bisect_right(im.keys,rva)-1
    if k>=0 and rva<im.pd[k][1]:
        fn=im.pd[k]; first=True
        while fn:
            h=im.read(fn[2],4); ver,flags=h[0]&7,h[0]>>3; cnt,freg,foff=h[2],h[3]&15,h[3]>>4
            if ver>2: bad[f'{os.path.basename(m[2])} unwind version {ver}']+=1; return None
            codes=struct.unpack(f'<{cnt}H',im.read(fn[2]+4,2*cnt)); off=rva-fn[0] if first else 1<<30; c=0
            while c<cnt:
                at,op,info=codes[c]&255,codes[c]>>8&15,codes[c]>>12; done=at<=off
                n=1
                if op==1: n=2 if info==0 else 3
                elif op in(4,8): n=2
                elif op in(5,9): n=3
                elif op==6: c+=1; continue
                if done:
                    if op==0: v=u(g['rsp'],'<Q'); g[R[info]]=v[0] if v else 0; g['rsp']+=8
                    elif op==1: g['rsp']+=codes[c+1]*8 if info==0 else codes[c+1]|codes[c+2]<<16
                    elif op==2: g['rsp']+=info*8+8
                    elif op==3: g['rsp']=g[R[freg]]-foff*16
                    elif op in(4,5):
                        o=codes[c+1]*8 if op==4 else codes[c+1]|codes[c+2]<<16
                        v=u(g['rsp']+o,'<Q'); g[R[info]]=v[0] if v else 0
                    elif op==10:
                        v=u(g['rsp']+(8 if info else 0),'<Q'); w=u(g['rsp']+(8 if info else 0)+24,'<Q')
                        if not v: return None
                        g['rsp']=w[0]; return v[0]
                c+=n
            fn=None
            if flags&4: fn=struct.unpack('<III',im.read((im.pd[k][2] if first else last)+4+2*((cnt+1)&~1),12)); last=fn[2]
            first=False
    v=u(g['rsp'],'<Q')
    if not v: return None
    g['rsp']+=8; return v[0]
H.SymFromAddrW.argtypes=[C.c_void_p,C.c_uint64,C.POINTER(C.c_uint64),C.c_void_p]
class Line(C.Structure): _fields_=[('Size',W.DWORD),('Key',C.c_void_p),('Num',W.DWORD),('File',W.LPWSTR),('Addr',C.c_uint64)]
H.SymGetLineFromAddrW64.argtypes=[C.c_void_p,C.c_uint64,C.POINTER(W.DWORD),C.POINTER(Line)]
def sym(a):
    i=bisect.bisect_right([m[0] for m in M],a)-1
    mod=os.path.basename(M[i][2]) if i>=0 and a<M[i][0]+M[i][1] else '?'
    buf=C.create_string_buffer(88+2*1024); struct.pack_into('<I',buf,0,88); struct.pack_into('<I',buf,80,1000); d=C.c_uint64()
    r=mod+(f'+{a-M[i][0]:#x}' if mod!='?' else f' {a:#x}')
    ex=getattr(imgs.get(M[i][0]),'exports',None) if mod!='?' else None
    if ex:
        k=bisect.bisect_right(ex,(a-M[i][0],'~'))-1
        if k>=0: r+=f' ~{ex[k][1]}+{a-M[i][0]-ex[k][0]:#x}'
    if H.SymFromAddrW(proc,a,C.byref(d),buf):
        l=struct.unpack_from('<I',buf,76)[0]; nm=buf.raw[84:84+2*l].decode('utf-16le','replace'); r=f'{mod}!{nm}+{d.value:#x}'
    ln=Line(); ln.Size=C.sizeof(Line); dd=W.DWORD()
    if mod.startswith('grid-app') and H.SymGetLineFromAddrW64(proc,a-1,C.byref(dd),C.byref(ln)): r+=f'  [{(ln.File or "")[-60:]}:{ln.Num}]'
    return r
if notes: print('notes:',*notes,sep='\n  ')
groups=collections.OrderedDict()
for tid,cs,cr in T:
    rip=struct.unpack_from('<Q',b,cr+0xf8)[0]; g=dict(zip(R,struct.unpack_from('<16Q',b,cr+0x78))); st=[]
    while rip and len(st)<120:
        st.append((rip,g['rsp'])); rip=step(rip,g)
        if rip and not module(rip): st.append((rip,0)); break
    regs=dict(zip('rax rcx rdx rbx rsp rbp rsi rdi r8 r9 r10 r11 r12 r13 r14 r15'.split(),struct.unpack_from('<16Q',b,cr+0x78)))
    groups.setdefault(tuple(a for a,_ in st),[]).append((tid,regs))
for st,ts in sorted(groups.items(),key=lambda g:-max(times.get(t,(0,0))[0] for t,_ in g[1])):
    print('\n=== '+', '.join(f"{t} '{names.get(t,'')}' {times.get(t,(0,0))[0]:.2f}s" for t,_ in ts))
    r=ts[0][1]; print('    rcx=%x rdx=%x r8=%x r9=%x'%(r['rcx'],r['rdx'],r['r8'],r['r9']))
    for a in st: print('   ',sym(a)[:230])

if bad: print('stacks cut short:',dict(bad))
