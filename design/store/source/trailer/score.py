# The music and sounds of the trailer, made from nothing into soundtrack.wav beside this file. Needs numpy.
from pathlib import Path
import numpy as np
import wave,json

HERE=Path(__file__).parent
SR=48000;DUR=26;N=SR*DUR;rng=np.random.default_rng(603)
drums=np.zeros((N,2));music=np.zeros((N,2));fx=np.zeros((N,2));events=[]
def add(bus,t,v,gain=1,pan=0):
    a=round(t*SR);n=min(len(v),N-a)
    if a<0 or n<=0:return
    if v.ndim==1:bus[a:a+n,0]+=v[:n]*gain*np.sqrt((1-pan)/2);bus[a:a+n,1]+=v[:n]*gain*np.sqrt((1+pan)/2)
    else:bus[a:a+n]+=v[:n]*gain
def filt(x,cut,kind='lowpass',order=2):
    f=np.fft.rfftfreq(len(x),1/SR)
    def low(c):return 1/np.sqrt(1+(f/c)**(2*order))
    def high(c):return (f/c)**order/np.sqrt(1+(f/c)**(2*order))
    response=high(cut[0])*low(cut[1]) if kind=='bandpass' else low(cut)
    return np.fft.irfft(np.fft.rfft(x)*response,n=len(x))
def env(u,a=.003,d=8):return (1-np.exp(-u/a))*np.exp(-u*d)
def kick():
    u=np.arange(int(.42*SR))/SR
    phase=2*np.pi*(47*u+(162-47)*.018*(1-np.exp(-u/.018)))
    body=np.sin(phase)*np.exp(-u*12)
    click=filt(rng.normal(size=len(u)),[1700,5500],'bandpass')*np.exp(-u*360)*.17
    return np.tanh((body+click)*1.8)*.40
def snare():
    u=np.arange(int(.25*SR))/SR
    noise=filt(rng.normal(size=len(u)),[1300,10000],'bandpass')
    clap=np.zeros_like(u)
    for off in [0,.011,.022]:clap+=np.where(u>=off,np.exp(-np.maximum(u-off,0)*65),0)
    tone=np.sin(2*np.pi*185*u)*np.exp(-u*32)*.24
    return (noise*clap*.15+tone)*(1-np.exp(-u*1800))
def hat(opened=False):
    dur=.20 if opened else .052;u=np.arange(int(dur*SR))/SR
    n=filt(rng.normal(size=len(u)),[6500,16500],'bandpass')
    metallic=sum(np.sin(2*np.pi*f*u) for f in [7421,9031,11131])* .04
    return (n+metallic)*env(u,.0005,22 if opened else 90)*.075
def rim():
    u=np.arange(int(.08*SR))/SR
    return (np.sin(2*np.pi*1780*u)+np.sin(2*np.pi*2543*u)*.6)*env(u,.0002,120)*.09
K=kick();S=snare();H=hat();OH=hat(True);R=rim()
beat=.5
for step in range(4,44):
    t=step*beat
    # Leave space for the editorial bridge and the final identity.
    if 17.5<=t<20.5:continue
    if t>=20.5:continue
    add(drums,t,K,1 if step%4==0 else .83)
    if step%2==1:add(drums,t,S,.94,.04)
    add(drums,t+.25,H,.90,-.28)
    if step%4==2:add(drums,t+.375,H,.44,.32)
    if step%4==3:add(drums,t+.25,OH,.58,.26)
    if step in [14,21,30,33]:add(drums,t+.375,R,.55,.30)
    events.append({'time':t,'event':'beat'})
for t in [0,.5,1,1.5]:add(drums,t,R,.7,-.15)
for t in [17.5,18,18.5,20.5]:add(drums,t,K,.75)

def bass(freq,dur=.28):
    u=np.arange(int(dur*SR))/SR
    # Controlled harmonics: a rounded analog bass with enough bite on small speakers.
    v=np.sin(2*np.pi*freq*u)*.8
    for k in range(2,8):v+=np.sin(2*np.pi*freq*k*u)/k*np.exp(-u*(5+k))*.42
    amp=np.minimum(u/.004,1)*np.minimum((dur-u)/.03,1)*np.exp(-u*3)
    return np.tanh(v*1.5)*amp*.18
# Am9 / Fmaj7 / Dm9 / Em7, arranged in two-second cells.
roots=[55,55,43.6535,43.6535,73.4162,73.4162,41.2034,55]
pattern=[(0,1,.30),(.375,1,.19),(.75,2,.23),(1.125,1,.18),(1.5,1,.30),(1.875,2,.11)]
for bar in range(8):
    start=2+2*bar;root=roots[bar]
    for off,octave,dur in pattern:
        if start+off<17.5:add(music,start+off,bass(root*octave,dur),1)

def synth(freq,dur=.50):
    u=np.arange(int(dur*SR))/SR
    v=np.zeros_like(u)
    for detune in [-.0035,0,.0035]:
        for h in range(1,9):v+=np.sin(2*np.pi*freq*(1+detune)*h*u)/h*np.exp(-u*(h*3+2))
    return np.tanh(v*.55)*env(u,.003,3)*.095
chords=[[220,261.6256,329.6276,493.8833],[174.6141,220,261.6256,329.6276],[146.8324,220,261.6256,329.6276],[164.8138,246.9417,293.6648,391.9954]]
for cell in range(10):
    start=cell*2;ch=chords[(cell//2)%4]
    if start>=17.5:continue
    for off,idx in [(0,0),(.25,2),(.75,1),(1.0,3),(1.5,2),(1.75,1)]:
        ts=start+off
        if ts>=17.5:continue
        gain=.45 if ts<2 else .68
        tone=synth(ch[idx]*2,.5);add(music,ts,tone,gain,.38*np.sin(cell+idx))
        add(music,ts+.375,tone,gain*.19,-.38*np.sin(cell+idx))
# Wide chord accents on the changes, with gentle long tails.
for start,ch in [(2,chords[0]),(6,chords[1]),(10,chords[2]),(14,chords[3])]:
    for i,f in enumerate(ch):add(music,start,synth(f,1.35),.25,(i-1.5)*.3)

def tap(t,index):
    u=np.arange(int(.045*SR))/SR
    n=filt(rng.normal(size=len(u)),[950,6800],'bandpass')
    woody=np.sin(2*np.pi*(780+index*23)*u)*np.exp(-u*105)
    sample=n*np.exp(-u*230)*.15+woody*.11
    add(fx,t,sample,1,(index%3-1)*.16)
    events.append({'time':t,'event':'key'})
for start,n,spacing in [(2.94,6,.12),(8.03,4,.15),(11.97,4,.16)]:
    for i in range(n):tap(start+i*spacing,i)
def whoosh(t,dur=.62,pan=0):
    u=np.arange(int(dur*SR))/SR
    n=filt(rng.normal(size=len(u)),[600,6400],'bandpass')
    envelope=np.sin(np.pi*u/dur)**2
    # A filtered air movement with a descending tonal layer, rather than a stock swoosh.
    phase=2*np.pi*(430*u-240*u*u/(2*dur))
    v=(n*.085+np.sin(phase)*.03)*envelope
    add(fx,t,v,1,pan)
for t,dur,pan in [(1.8,.58,.20),(2.75,.82,-.15),(7.45,.8,.14),(10.8,.75,.36),(11.75,.76,-.25),(17.4,.34,0),(20.15,.66,-.18)]:whoosh(t,dur,pan)
def expand(t,f):
    u=np.arange(int(.42*SR))/SR
    pop=np.sin(2*np.pi*(190*u+60*.017*(1-np.exp(-u/.017))))*env(u,.0008,33)*.17
    chime=(np.sin(2*np.pi*f*u)+.26*np.sin(2*np.pi*f*2*u))*env(u,.002,12)*.10
    add(fx,t,pop+chime)
    add(fx,t+.15,chime,.22,.35)
    events.append({'time':t,'event':'expansion'})
for t,f in [(4,880),(9,1046.5),(13,1318.5)]:expand(t,f)
for t,f in [(17.5,440),(18.0,659.255)]:expand(t,f)
# Brand signature: three clean notes, low impact, stereo tail.
for i,f in enumerate([440,523.251,659.255]):
    t=20.75+i*.25;u=np.arange(int(3.1*SR))/SR
    v=(np.sin(2*np.pi*f*u)+.17*np.sin(2*np.pi*f*2*u))*env(u,.006,1.7)*.075
    add(music,t,v,1,(i-1)*.25);add(music,t+.5,v,.22,-(i-1)*.25)
add(drums,20.5,K,.6)
add(music,20.5,bass(55,.9),1.1)

# Short diffuse room on music and transitions; the kick and clicks remain direct.
wet=np.zeros_like(music)
for delay,gain in [(.071,.10),(.113,.07),(.179,.05),(.263,.035)]:
    d=round(delay*SR);wet[d:,0]+=(music+fx)[:-d,1]*gain;wet[d:,1]+=(music+fx)[:-d,0]*gain
t=np.arange(N)/SR
duck=np.ones(N)
for hit in np.arange(2,17.5,.5):
    a=round(hit*SR);l=int(.30*SR);u=np.arange(l)/SR;duck[a:a+l]*=(1-.34*np.exp(-u*15))
music*=duck[:,None]
mix=drums+music+fx+wet
mix*=np.minimum(t/.018,1)[:,None]*np.clip((26-t)/1.35,0,1)[:,None]
mix=np.tanh(mix*1.05)
peak=float(np.max(np.abs(mix)));mix*=.86/max(peak,.86)
with wave.open(str(HERE/'soundtrack.wav'),'wb') as w:
    w.setnchannels(2);w.setsampwidth(2);w.setframerate(SR);w.writeframes((mix*32767).astype('<i2').tobytes())
print('NEW SCORE: 120 BPM, stereo 48kHz; peak',round(peak,4),'RMS',round(float(np.sqrt(np.mean(mix**2))),4))
