// Draws motion.html frame by frame over design/store/trailer.mp4, with the music of score.py.
// Needs Node with Playwright, Edge and ffmpeg.
import path from 'node:path';import {spawn} from 'node:child_process';import {once} from 'node:events';import {pathToFileURL} from 'node:url';
import {chromium} from 'playwright';
const here=import.meta.dirname;
const b=await chromium.launch({headless:true,channel:'msedge'});const p=await b.newPage({viewport:{width:1920,height:1080},deviceScaleFactor:1});const errors=[];p.on('pageerror',e=>errors.push(e.message));await p.goto(`${pathToFileURL(here)}/motion.html?export=1`);await p.evaluate(()=>window.ready);
const fps=60,total=26*fps;const ff=spawn('ffmpeg',['-y','-hide_banner','-loglevel','warning','-f','image2pipe','-vcodec','png','-framerate',String(fps),'-i','pipe:0','-i',here+'/soundtrack.wav','-c:v','libx264','-preset','fast','-crf','17','-pix_fmt','yuv420p','-profile:v','high','-level','4.2','-af','loudnorm=I=-16:TP=-1.5:LRA=9','-c:a','aac','-b:a','256k','-ar','48000','-movflags','+faststart','-t','26',path.join(here,'..','..','trailer.mp4')],{windowsHide:true,stdio:['pipe','ignore','pipe']});let stderr='';ff.stderr.on('data',d=>stderr+=d);ff.stdin.on('error',()=>{});const finished=once(ff,'close');
for(let i=0;i<total;i++){await p.evaluate(t=>render(t),i/fps);const frame=await p.screenshot({type:'png'});if(!ff.stdin.write(frame))await once(ff.stdin,'drain');if(i%180===0)console.log(`Rendering ${Math.round(i/total*100)}% (${i/fps}s)`);}
ff.stdin.end();const [exit]=await finished;await b.close();if(exit!==0||errors.length)throw Error(stderr+'\n'+errors.join('\n'));
