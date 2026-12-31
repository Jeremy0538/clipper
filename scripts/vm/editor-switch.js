// The way between the quick editor (Simple) and the big one, in the real app. Only for the VM: it
// removes all videos there. Needs two clips of 16 s or more, one with a camera.
//   scripts/vm/vm.sh start --js scripts/vm/editor-switch.js, then: vm.sh log | grep SWITCH
const L=(c,n,x)=>uiLog("SWITCH "+(c?"PASS ":"FAIL ")+n+" "+JSON.stringify(x??"").slice(0,700));
const W=(ms)=>new Promise(r=>setTimeout(r,ms)); const until=async(f,ms=12000)=>{const e=Date.now()+ms;while(Date.now()<e){try{if(await f())return true}catch{}await W(150)}return false};
const norm=()=>JSON.stringify([st.doc.items,st.doc.layers],(k,v)=>v&&typeof v==="object"&&!Array.isArray(v)?Object.fromEntries(Object.entries(v).sort(([a],[b])=>a<b?-1:1)):v);
const vis=(id)=>!$(id).classList.contains("hidden"), near=(a,b)=>Math.abs(a-b)<.02;
const pick=async(n,save=true)=>{await openEditorSettings();await W(250);const s=$("opt-level");s.value=n;s.onchange({target:s});await W(300);save?$("set-save").click():await cancelSettings();await W(1500)};
const quickReady=()=>vis("view-editor")&&ed.info&&ed.from;
try{
for(const p of await invoke("project_list")) await invoke("project_delete",{id:p.id});
localStorage.removeItem("clipper-editor"); LV.now=1; await loadClips(); await W(500);
const long=lastAll.filter(c=>c.kind==="video"&&c.duration>=16); let q; for(const c of long){const p=await invoke("project_probe",{path:c.path}).catch(()=>null); if(p?.own_cam&&p.tracks.length>1){q=c;break}} L(!!q,"a clip with a camera",q?.name);
L(!document.querySelector(".lv-pick,.lv-one"),"no buttons in the editors");
await openClip(q); await until(()=>ed.info&&ed.tracks.length&&ec.cam); L(vis("view-editor"),"Simple opens quick");
await pick(2); await until(()=>st.doc); L(vis("view-studio")&&!vis("view-editor"),"to Advanced: big editor");
await studioClose(); await W(600); const n0=(await invoke("project_list")).length;
const q2=long.find(c=>c!==q); await openClip(q2); await until(()=>st.doc); await W(500); await studioClose(); await W(500);
L((await invoke("project_list")).length===n0,"only looking keeps no video",n0);
await openClip(q); await until(()=>st.doc); await W(600);
// two pieces: 2..8 and 10..14, a text, zoom, volume
stEdit(()=>{const i=st.doc.items[0];trimItem(i,120,i.len-14*60);},{ripple:true}); st.sel.clear(); st.t=360; stSplit(); await W(200);
stEdit(()=>trimItem(st.doc.items[1],120,0),{ripple:true});
stEdit(()=>{st.doc.items[0].zooms=[{at:30,len:60,s:2,x:.5,y:.5,ease:20}];st.doc.items[0].fin=20;for(const i of st.doc.items)i.tv=Object.fromEntries(stMedia(i).tracks.map((_,k)=>[k,k===1?.5:1]));st.doc.layers.push({id:"txt1",at:400,lane:3,len:100,text:"Hi",x:.5,y:.2,s:1});}); await W(300);
const id=st.id, before=norm();
L(near(st.doc.items[0].in,2)&&near(st.doc.items[1].in,10)&&st.doc.layers.filter(isCam).length===2,"made",[st.doc.items,st.doc.layers]);
await pick(1); await until(quickReady); await W(700);
L(vis("view-editor")&&!vis("view-studio")&&!st.doc,"Simple: quick editor is there",$("mo-msg").textContent);
L(near(ed.start,2)&&near(ed.end,14)&&JSON.stringify(quickParts().map(p=>p.map(Math.round)))==="[[2,8],[10,14]]","same cuts",[ed.start,ed.end,ed.segs]);
L($("ed-fade").checked&&ed.tracks.some(t=>near(t.gain.gain.value,.5))&&!!clipCamPlace(),"volume, fade, camera",[ed.tracks.map(t=>[t.s.index,t.gain.gain.value]),clipCamPlace()]);
await pick(2); await until(()=>st.doc); await W(700);
L(st.id===id&&norm()===before&&!st.undo.length,"back, nothing changed: exactly the same",st.id);
await pick(1,false); L(LV.now===2&&vis("view-studio"),"Cancel puts it back",LV.now);
await pick(1); await until(quickReady); await W(500);
// cut 4..5 out, end at 12
ed.end=snap(12); const s0=ed.segs[0]; ed.segs.splice(0,1,{a:s0.a,b:snap(4),keep:true},{a:snap(4),b:snap(5),keep:false},{a:snap(5),b:s0.b,keep:true}); ed.tracks[0].gain.gain.value=.25; renderTimeline();
L(true,"wanted",quickParts());
await pick(2); await until(()=>st.doc); await W(800);
const it=st.doc.items, src=it.map(i=>[i.in,i.in+i.len/60]);
L(st.id===id&&src.length===4-1&&[[2,4],[5,8],[10,12]].every((w,k)=>near(w[0],src[k][0])&&near(w[1],src[k][1])),"changed cuts are in the video",src);
L(st.doc.layers.some(l=>l.id==="txt1")&&it.some(i=>i.zooms?.length),"text and zoom stayed",[it,st.doc.layers.filter(l=>!isCam(l))]);
const cams=st.doc.layers.filter(isCam), s=starts(); L(cams.length===3&&cams.every(c=>it.some((i,k)=>Math.abs(c.at-s[k])<=1&&Math.abs(c.len-i.len)<=1&&near(c.in-i.in,.5))),"camera cut along",cams);
L(it.every(i=>Object.values(i.tv).includes(.25)),"volume went along",it.map(i=>i.tv));
L(st.undo.length===1,"one Undo",st.undo.length); stUndo(); await W(300); L(norm()===before,"Undo gives all back"); stRedo(); await W(400);
await pick(1); await until(quickReady); await W(500); ec.cam.place={x:.1,y:.1,w:.3}; ecDraw(); 
await pick(2); await until(()=>st.doc); await W(700); { const c=st.doc.layers.filter(isCam), r=c[0]&&rectOf(c[0]); L(c.length===3&&c.every(l=>{const r=rectOf(l);return near(r.x/st.doc.w,.1)&&near(r.y/st.doc.h,.1)&&near(r.w/st.doc.w,.3)}),"moved camera goes along",r); }
await pick(1); await until(quickReady); await W(500); ec.on=false; $("ed-fade").checked=false; ecSync(); await pick(2); await until(()=>st.doc); await W(700); L(!st.doc.layers.some(isCam)&&st.doc.layers.length===1&&!st.doc.items[0].fin,"camera and fade off go along",st.doc.layers);
const o=ownClip(q2); await addClip(o); await W(600); if(st.doc.items.length<4){L(false,"add clip",st.doc.items.length)}
await pick(1); await W(500); L(vis("view-studio")&&!!st.doc,"more clips: stays",$("mo-msg").textContent);
await studioClose(); await W(500);
lvSet(2); await openClip(q); await until(()=>st.doc); await W(500); L(st.id!==id&&st.doc.items.length===1,"a clip of a longer video opens alone",st.doc.items.length); await studioClose(); await W(500);
// Later, from the library: new cuts go into the video that is there.
const basic=async()=>{lvSet(1); await openClip(q); await until(()=>ed.was&&ed.info?.path===q.path); await W(400)};
await basic(); ed.end=snap(12); await pick(2); await until(()=>st.doc); await W(700); const id2=st.id; L(id2!==id&&near(itemEnd(st.doc.items[0]),12),"new video, cut at 12",st.doc.items);
stEdit(()=>st.doc.layers.push({id:"txt2",at:200,lane:3,len:60,text:"Hi",x:.5,y:.2,s:1})); await studioClose(); await W(1200);
await basic(); L(!ed.from,"opened from the library"); ed.start=snap(3); await pick(2); await until(()=>st.doc); await W(700);
L(st.id===id2&&near(st.doc.items[0].in,3)&&st.doc.layers.some(l=>l.id==="txt2"),"later cuts go into that video",[st.id,id2,st.doc.items]);
// The same moment twice (a replay) can't be shown in Simple: nothing may get lost.
stEdit(()=>{const r=JSON.parse(JSON.stringify(st.doc.items[0]));r.id=stUid();r.in=6;r.len=120;st.doc.items.push(r)}); const twice=norm();
await pick(1); await W(500); L(vis("view-studio")&&norm()===twice,"a replay stays in the big editor",$("mo-msg").textContent); await studioClose(); await W(1200);
await basic(); ed.end=snap(9); await pick(2); await until(()=>st.doc); await W(700); L(st.id!==id2&&st.doc.items.length===1&&near(itemEnd(st.doc.items[0]),9),"cuts that can't go in: a new video",st.doc.items);
const kept=await invoke("project_load",{id:id2}); L(kept.items.length===2,"the replay is still there",kept.items.length); await studioClose(); await W(500);
await basic(); togglePlay(); await W(400); $("ed-gear").click(); await W(600); L(settingsOpen()&&edv.paused&&$("ed-gear").offsetWidth>0,"Settings from the quick editor, and it pauses"); await cancelSettings(); await W(500); L(vis("view-editor")&&ed.info,"and back"); await closeEditor();
}catch(e){L(false,"stopped",String(e&&e.stack||e))}
localStorage.removeItem("clipper-editor"); uiLog("SWITCH DONE");
