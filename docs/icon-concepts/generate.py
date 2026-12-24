"""Draws the 12 icon candidates and sheet.html, an overview of them."""
import math,base64
B,N,K,W,L,O,Y,R,T,V,G="#1f3fd6","#142a92","#17191c","#fff","#eceeea","#f28a1c","#ffc83d","#e23b2e","#0f8f8c","#6b3fd4","#c3c8c0"
n=[0]
def gr(a,b,x2=0,y2=1):
    n[0]+=1; i=f"g{n[0]}"; return f'<defs><linearGradient id="{i}" x1="0" y1="0" x2="{x2}" y2="{y2}"><stop stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs>',f"url(#{i})"
def rect(x,y,w,h,r,f,e=""): return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{f}" {e}/>'
def circ(x,y,r,f,e=""): return f'<circle cx="{x}" cy="{y}" r="{r}" fill="{f}" {e}/>'
def path(d,f="none",e=""): return f'<path d="{d}" fill="{f}" {e}/>'
def st(c,w): return f'stroke="{c}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"'
def line(d,c,w): return path(d,"none",st(c,w))
def g(b,t): return f'<g transform="{t}">{b}</g>'
def tile(f): return rect(0,0,256,256,58,f)
def ptr(x,y,s,f,rot=0,e=""): return g(path("M0 0V106L24 84L43 124L64 114L45 75L77 72Z",f,e),f"translate({x} {y}) rotate({rot}) scale({s})")
def kite(x,y,s,f,rot=0): return g(path("M0 -60L40 50L0 28L-40 50Z",f),f"translate({x} {y}) rotate({rot}) scale({s})")
def mouse(cx,cy,w,h,f,d,wh=None):
    t=cy-h/2; b=rect(cx-w/2,t,w,h,w/2,f)+rect(cx-w*.05,t,w*.1,h*.24,0,d)+rect(cx-w*.14,t+h*.15,w*.28,h*.3,w*.14,d)
    return b+(rect(cx-w*.07,t+h*.2,w*.14,h*.2,w*.07,wh) if wh else "")
def cap(x,y,s,top,side,inner=""): return g(rect(0,0,100,112,24,side)+rect(0,0,100,92,24,top)+inner,f"translate({x} {y}) scale({s})")
def cm(d,wh=None): return rect(45.5,0,9,26,0,d)+rect(39,18,22,40,11,d)+(rect(45,24,10,27,5,wh) if wh else "")
def wind(x,y,s,f,rot=0,hole=None):
    r=lambda c:f"M52 {c-20}A20 20 0 1 1 52 {c+20}A20 20 0 1 1 52 {c-20}ZM52 {c-8}A8 8 0 1 0 52 {c+8}A8 8 0 1 0 52 {c-8}Z"
    return g(path(r(-20),f,'fill-rule="evenodd"')+path(r(20),f,'fill-rule="evenodd"')+rect(-4,-7,64,14,4,f),f"translate({x} {y}) rotate({rot}) scale({s})")
def gear(cx,cy,r,k,f,hole=0,hf=W):
    t="".join(rect(cx-r*.16,cy-r*1.22,r*.32,r*.5,r*.07,f,f'transform="rotate({i*360/k} {cx} {cy})"') for i in range(k))
    return t+circ(cx,cy,r,f)+(circ(cx,cy,hole,hf) if hole else "")
def pol(cx,cy,r,a): a=math.radians(a); return cx+r*math.sin(a),cy-r*math.cos(a)
def arc(cx,cy,r,a,b):
    x,y=pol(cx,cy,r,a); u,v=pol(cx,cy,r,b); return f"M{x:.1f} {y:.1f}A{r} {r} 0 {int(b-a>180)} 1 {u:.1f} {v:.1f}"
def px(rows,cols,u,x0,y0): return "".join(rect(x0+i*u,y0+j*u,u+.4,u+.4,0,cols[c]) for j,r in enumerate(rows) for i,c in enumerate(r) if c in cols)
def iso(cx,cy,s,t,l,r,inner=""): # cube seen from the corner
    return g(path("M-80 0L0 40V84L-80 44Z",l,st(l,14))+path("M80 0L0 40V84L80 44Z",r,st(r,14))+path("M0 -40L80 0L0 40L-80 0Z",t,st(t,14))+inner,f"translate({cx} {cy}) scale({s})")
P,PK,GR,GD="#ffd9df","#ff9fb0","#7d8694","#59606b"
CO,CD="#ff7f6b","#c94431"
def clip(bg,b):
    n[0]+=1; i=f"c{n[0]}"; return f'<clipPath id="{i}"><rect width="256" height="256" rx="58"/></clipPath><g clip-path="url(#{i})">{rect(0,0,256,256,0,bg)}{b}</g>'
def lsh(x,y,s,c): # 45 degree shadow of a keycap
    w,h,r=100*s,112*s,24*s; k=r*(1-.7071); return path(f"M{x+w-k:.1f} {y+k:.1f}l300 300L{x+k+300:.1f} {y+h-k+300:.1f}L{x+k:.1f} {y+h-k:.1f}Z",c)
def esh(x,y,r,c): return line(f"M{x} {y}l300 300",c,2*r).replace("round","butt",1)
def ears(f,i,x1=74,x2=182,y=72,r=33): return "".join(circ(x,y,r,f)+circ(x,y,r*.53,i) for x in(x1,x2))
def face(c,sm=True): return circ(27,59,5.5,c)+circ(73,59,5.5,c)+(line("M38 68Q50 79 62 68",c,4.8) if sm else "")
def nap(c): return line("M20 58Q27 65 34 58M66 58Q73 65 80 58M42 70Q50 77 58 70",c,4.8)
CX,CY,CS=58,62,1.4
def key(top,side,inner): return cap(CX,CY,CS,top,side,inner)
def tail(c,w=9): return line("M128 212V222C128 240 176 240 190 220S222 204 230 214",c,w)
J=[
("01","Keycap mouse, teal",clip(T,lsh(58,50,1.4,"#0a6664")+cap(58,50,1.4,W,"#a9dcd9",cm(T)))),
("02","Keycap mouse, blue",clip(B,lsh(58,50,1.4,N)+cap(58,50,1.4,W,"#b9c5f7",cm(B)))),
("03","Keycap mouse, orange wheel",clip(B,lsh(58,50,1.4,N)+cap(58,50,1.4,W,"#b9c5f7",cm(N,O)))),
("04","Mouse with ears",clip(P,tail(GD)+ears(GD,PK)+mouse(128,136,116,152,GR,GD,W))),
("05","Mouse with ears and a face",clip(P,tail(GD)+ears(GD,PK)+mouse(128,136,120,156,GR,GD,W)+circ(100,152,7,K)+circ(156,152,7,K)+line("M114 170Q128 183 142 170",K,6))),
("06","Smiling key, tilted",clip("#ffe3a8",g(cap(54,46,1.48,CO,CD,cm(W)+face(K)),"rotate(-8 128 128)"))),
("07","Smiling key, long shadow",clip(T,lsh(58,50,1.4,"#0a6664")+cap(58,50,1.4,CO,CD,cm(W)+face(K)))),
("08","Smiling key, sticker",g(rect(43,31,170,190,46,W,'stroke="#c9cdc5" stroke-width="4"')+cap(56,44,1.44,"#4a67f0",N,cm(W)+face(W)),"rotate(-8 128 128)")),
("09","Key with ears, smile and shadow, teal",clip(T,esh(74,72,33,"#0a6664")+esh(182,72,33,"#0a6664")+lsh(CX,CY,CS,"#0a6664")+ears("#a9dcd9",PK)+key(W,"#a9dcd9",cm(T)+face(K)))),
("10","Key with ears, smile and shadow, blue",clip(B,esh(74,72,33,N)+esh(182,72,33,N)+lsh(CX,CY,CS,N)+ears("#b9c5f7",O)+key(W,"#b9c5f7",cm(B)+face(K)))),
("11","Key with ears and shadow, no face",clip(B,esh(74,72,33,N)+esh(182,72,33,N)+lsh(CX,CY,CS,N)+ears("#b9c5f7",O)+key(W,"#b9c5f7",cm(B)))),
("12","Key with ears, smile and tail",clip(P,tail(CD)+ears(CD,PK)+key(CO,CD,cm(W)+face(K)))),
]
h=""
for i,(c,nm,b) in enumerate(J):
    x=f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">{b}</svg>'
    open(f"{c}.svg","w",encoding="utf-8",newline="\n").write(x+"\n"); u="data:image/svg+xml;base64,"+base64.b64encode(x.encode()).decode()
    tag=' <i>chosen</i>' if c=='12' else ''
    h+=f'<div><img src="{u}" width=180><img src="{u}" width=48><img src="{u}" width=32><img src="{u}" width=16><p><b>{int(c)}</b> {nm}{tag}</p></div>'
open("sheet.html","w",encoding="utf-8").write(f'<!doctype html><meta charset=utf-8><style>body{{margin:0;padding:30px 36px;background:#f6f7f4;font:19px "Segoe UI";color:#17191c;display:grid;grid-template-columns:repeat(4,1fr);gap:26px 20px}}img{{vertical-align:bottom;margin-right:9px}}p{{margin:8px 0 0}}b{{font-size:23px}}i{{font-style:normal;font-weight:700;color:#fff;background:#c94431;border-radius:6px;padding:1px 8px}}</style>{h}')
