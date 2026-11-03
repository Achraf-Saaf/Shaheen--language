const fs=require('fs'),path=require('path');
const root='A:\\wtd\\wtd';
function walk(d,ext,skip=[]){let out=[];if(!fs.existsSync(d))return out;for(const x of fs.readdirSync(d,{withFileTypes:true})){const p=path.join(d,x.name);if(x.isDirectory()){if(!skip.some(s=>p.toLowerCase().includes(s.toLowerCase())))out.push(...walk(p,ext,skip));}else if(x.isFile()&&ext.some(e=>p.toLowerCase().endsWith(e)))out.push(p);}return out;}
const sha=['tests','examples','src\\stdlib'].flatMap(d=>walk(path.join(root,d),['.sha']));
const rust=['src','tests','shahin_ide'].flatMap(d=>walk(path.join(root,d),['.rs'],['rust-1.94.1','.kilo','target','node_modules']));
const texts=rust.map(f=>({f,s:fs.readFileSync(f,'utf8')}));
const refs=[];for(const f of sha){const rel=path.relative(root,f).replace(/\\/g,'/'),base=path.basename(f);const hits=texts.filter(t=>t.s.includes(rel)||t.s.includes(base));if(hits.length)refs.push({file:rel,refs:hits.length,samples:hits.slice(0,3).map(x=>path.relative(root,x.f).replace(/\\/g,'/'))});}
const dynamic=texts.filter(t=>/read_dir|WalkDir|walkdir|glob|include_dir|include_str|\.sha/u.test(t.s)).map(t=>path.relative(root,t.f).replace(/\\/g,'/'));
const srcFiles=walk(path.join(root,'src'),['.rs'],['rust-1.94.1']);
const moj=/Ã[\u0080-\u00BF]|Â[\u0080-\u00BF]|â[\u0080-\u00BF]|ï¿½|ðŸ|Ð[\u0080-\u00BF]|Ñ[\u0080-\u00BF]/u;
const bad=[];for(const f of srcFiles){const lines=fs.readFileSync(f,'utf8').split(/\r?\n/);lines.forEach((line,i)=>{if(moj.test(line))bad.push({file:path.relative(root,f).replace(/\\/g,'/'),line:i+1,text:line.trim().slice(0,220)});});}
console.log(JSON.stringify({shaFiles:sha.length,rustFilesScanned:rust.length,shaExplicitlyReferenced:refs.length,explicitReferenceSamples:refs.slice(0,100),dynamicDiscoveryFiles:dynamic,srcRustFiles:srcFiles.length,mojibakeLineCount:bad.length,mojibake:bad.slice(0,250)},null,2));