// Sample library. Folders and counts are invented, and so are most titles.
// PAL: per first letter -> [ground, deep, second, pale, ink]
const PAL = {
  "A": ["#D02C2A","#920521","#F5AE39","#FEE1D3","#FFFFFF"],
  "B": ["#E45128","#8E0B03","#EBB432","#FEE2CE","#17130F"],
  "C": ["#F0772D","#9D3901","#DBBC33","#FDE3C9","#17130F"],
  "D": ["#FB9A32","#AA5907","#D15B58","#F7E6C7","#17130F"],
  "E": ["#FCB52C","#AE7102","#CF6139","#EFE9C7","#17130F"],
  "F": ["#FAD03E","#B38805","#C96811","#E8EBC9","#17130F"],
  "G": ["#E8DC59","#A7921F","#BD7200","#E1EECD","#17130F"],
  "H": ["#BDC83A","#827F04","#B27901","#DCEFD1","#17130F"],
  "I": ["#87AE3A","#566606","#14DCB6","#D6F1D6","#17130F"],
  "J": ["#3E7F39","#285114","#02D9D1","#CEF2DF","#FFFFFF"],
  "K": ["#256E43","#10431D","#15D7E2","#CAF2E5","#FFFFFF"],
  "L": ["#195A44","#00321E","#17D4F4","#C7F2EC","#FFFFFF"],
  "M": ["#167A69","#034F3E","#4BCEFD","#C6F2F3","#FFFFFF"],
  "N": ["#209993","#05544C","#72C8FE","#C6F1F9","#17130F"],
  "O": ["#41B0BB","#036B6E","#8DC2FE","#C9EFFE","#17130F"],
  "P": ["#6BBEDA","#307A8B","#009B8E","#D3ECFF","#17130F"],
  "Q": ["#2F9CD8","#095A7A","#B8B4FD","#DBE9FE","#17130F"],
  "R": ["#0772CC","#024E7F","#C9ACFF","#E0E7FF","#FFFFFF"],
  "S": ["#0A4AC5","#003169","#D8A5FE","#E4E6FE","#FFFFFF"],
  "T": ["#28309A","#040B62","#E89CF9","#E8E4FD","#FFFFFF"],
  "U": ["#382676","#130345","#F996E2","#EFE1FE","#FFFFFF"],
  "V": ["#623186","#351158","#FE9AC0","#F9DEF7","#FFFFFF"],
  "W": ["#9A3C99","#641D6F","#FE9FA5","#FEDDED","#FFFFFF"],
  "X": ["#D15AA3","#7C2366","#FEA28E","#FFDEE4","#17130F"],
  "Y": ["#EF90AE","#9C5473","#AF64BB","#FDE0DF","#17130F"],
  "Z": ["#AE2845","#75002E","#FEA754","#FDE1DA","#FFFFFF"],
  "#": ["#2B2B2E","#151517","#8E8E93","#E4E4E6","#FFFFFF"],
};
const FOLDERS = [["Computer Science",1400],["Design",71],["Weekends",29],["Working Life",22],["Game Dev",20],["Mathematics",10],["Art",8],["Thinking",4],["Money",3],["3D",2],["Architecture",2],["Film",2],["Keepsakes",2],["Talks",2],["Science",2],["Philosophy",1],["Short Fiction",1],["日本語",0],["Not in a folder",2]];

function rng(seed){let a=seed>>>0;return()=>{a=a+0x6D2B79F5|0;let t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296}}
function hash(s){let h=2166136261;for(const c of s){h^=c.codePointAt(0);h=Math.imul(h,16777619)}return h>>>0}
const sortKey=t=>t.replace(/^(the|an?)\s+/i,'').toLowerCase();
const letterOf=t=>{const c=sortKey(t)[0]?.toUpperCase();return c>='A'&&c<='Z'?c:'#'};

const LIB=(()=>{
  const r=rng(1583), out=[], pick=a=>a[Math.floor(r()*a.length)];
  const topics="Algorithms|Assembly Language|Bayesian Networks|Bootloaders|Branch Prediction|Cache Coherence|Category Theory|Coding Theory|Combinatorial Search|Compilers|Computability|Computational Geometry|Computer Arithmetic|Computer Graphics|Concurrency|Consensus Protocols|Constraint Solving|Cryptography|Data Compression|Databases|Debuggers|Decision Procedures|Device Drivers|Digital Logic|Distributed Systems|Dynamic Linking|Embedded Systems|Error Correction|File Systems|Floating Point|Formal Languages|Functional Programming|Garbage Collection|Graph Drawing|Graph Theory|Hash Tables|Hypervisors|Image Processing|Information Retrieval|Interpreters|Jump Tables|Kernel Design|Lambda Calculus|Lexical Analysis|Linear Programming|Linkers and Loaders|Lock-Free Structures|Logic Programming|Machine Learning|Memory Allocators|Memory Models|Microcode|Model Checking|Multiprocessors|Network Protocols|Neural Networks|Numerical Methods|Object Systems|Operating Systems|Parallel Programming|Parsing|Pattern Matching|Persistent Structures|Pipelining|Process Calculi|Program Analysis|Query Optimisation|Queueing Theory|Randomised Algorithms|Real-Time Systems|Register Allocation|Regular Expressions|Reverse Engineering|Robotics|Schedulers|Signal Processing|Software Testing|Sorting|Static Analysis|String Searching|Symbolic Execution|Term Rewriting|Text Editors|Threads|Transaction Processing|Type Systems|Undecidability|Unix Internals|User Interfaces|Vector Machines|Verification|Virtual Memory|Virtual Machines|VLSI Layout|Window Systems|Wireless Networks|X.25 and After|Yield Analysis|Zero-Knowledge Proofs".split('|');
  const forms=[t=>t,t=>t,...["in Depth","Revisited","by Example","at Scale","for the Curious","Without Magic","and Practice","Field Notes","Past and Present","in Seven Weeks","Workbook","Compendium","for Small Machines"].map(x=>t=>t+" "+x),t=>t+" in Practice",t=>"An Introduction to "+t,t=>"Notes on "+t,t=>t+": A Working Guide",t=>"Foundations of "+t,t=>t+" from First Principles",t=>"The "+t+" Handbook",t=>"Lectures on "+t,t=>t+" for Working Programmers",t=>"Understanding "+t,t=>"Problems in "+t,t=>"Modern "+t,t=>t+", Second Edition",t=>"A Short Course in "+t,t=>"Practical "+t,t=>t+" Explained",t=>"Advanced Topics in "+t,t=>"Building "+t,t=>"Experiments with "+t,t=>t+" and Its Limits",t=>"Reading "+t,t=>"Zen and "+t,t=>"Why "+t+" Works",t=>"Quick Reference: "+t,t=>"Key Results in "+t,t=>"Observations on "+t,t=>"Exercises in "+t,t=>"Unfinished Thoughts on "+t];
  const set=new Set();
  const add=(t,f,o={})=>{const id=out.length;const k=o.k||'pdf';
    const b={id,t,a:o.a||'',f,k,pp:o.pp||Math.round(60+r()*r()*900),mb:+(o.mb||(k==='epub'?.4+r()*6:1+r()*r()*90)).toFixed(1),p:o.p||0,seen:o.seen??Math.round(20+r()*900),cached:!!o.cached,broken:!!o.broken,page:o.page??(k==='pdf'&&r()<.12)};
    b.file=o.file||t.toLowerCase().replace(/[^a-z0-9一-龥]+/g,'-').replace(/^-|-$/g,'')+'.'+k; b.key=sortKey(t); b.l=letterOf(t); out.push(b); return b};
  // A few real titles
  add("Refactoring UI","Design",{pp:252,p:.41,seen:1,cached:true,page:false});
  add("The Animator's Survival Kit","Design",{pp:342,p:.18,seen:3,cached:true,page:false,mb:88.4});
  ["Fun With a Pencil","Drawing the Head and Hands","Creative Illustration","Successful Drawing","Eye of the Painter"].forEach((t,i)=>add(t,"Art",{a:"Andrew Loomis",p:i==1?.63:0,seen:i==1?6:200+i*30,cached:i==1,page:false,mb:40+i*9}));
  add("Design for Hackers","Design",{page:false});add("Evil by Design","Design",{k:'epub'});add("About Face","Design",{page:false});add("Understanding Color","Design",{page:false,p:.08,seen:12,cached:true});
  add("Destruction and Creation","Thinking",{pp:9,mb:.3,page:true,p:1,seen:20,cached:true});
  add("SPARC v9 Architecture Manual","Computer Science",{pp:399,mb:2.1,file:"sparcv9.pdf",page:false});
  add("Thus Spake Zarathustra","Philosophy",{k:'epub',a:"Friedrich Nietzsche",pp:311,p:.1,seen:0,cached:true,mb:.9});
  add("Virtual Memory, Page by Page","Computer Science",{pp:8,p:.25,seen:2,cached:true,page:false,mb:1.2});
  // Untidy files
  [["cs lecture 07 scheduling FINAL (2)","cs_lecture_07_scheduling_FINAL (2).pdf"],["0043 scan","0043_scan.pdf"],["untitled document 3","untitled-document-3.pdf"],["2011 06 distributed systems reading list with annotations and corrections from the second seminar, revised","2011-06-distributed-systems-reading-list-with-annotations-and-corrections-from-the-second-seminar-revised.pdf"],["thesis draft v12 comments","thesis_draft_v12_comments.pdf"],["7 notes on lexers","7_notes_on_lexers.pdf"],["1998 workshop proceedings part 2 of 4","1998_workshop_proceedings_part2of4.pdf"]].forEach(([t,file],i)=>add(t,"Computer Science",{file,broken:i==1,mb:i==1?.01:null,page:false}));
  const small={
    "Weekends":"A Field Guide to Doing Nothing|Bread on Sundays|Card Games for Four|Cold Water Swimming|Evenings by the Harbour|Fermenting at Home|Gardens on Balconies|How to Whistle|Island Walks|Kites and Knots|Long Train Journeys|Night Markets|Old Coffee Shops|One Pot, Many Dinners|Paper Boats|Quiet Hobbies|Radio at Midnight|Slow Cycling|Small Repairs|Stargazing from the City|Tea, Mostly|The Weekend Carpenter|Tide Tables|Unhurried Cooking|Vinyl and Dust|Watching Birds Badly|Winter Soups|Year of Picnics|Ziplines and Other Mistakes",
    "Working Life":"Asking Better Questions|Being New in Charge|Calm Under Load|Deciding in the Open|Feedback Without Fear|First Ninety Conversations|Giving Away the Work|Hard Talks, Kindly|Hiring for Slope|Leading Quietly|Meetings Worth Having|Notes to a New Manager|On Trust|One to Ones|Planning for Surprise|Running a Small Team|Saying No Well|Teams That Last|The Listening Habit|Two Kinds of Urgent|When Projects Drift|Writing for Busy People",
    "Game Dev":"Animation Curves by Feel|Boss Fights, Dissected|Camera Work in 2D|Collision, Gently|Dialogue Trees|Economy Design|Enemy Behaviour|Feel First|Fixed Timesteps|Grid Worlds|Juice and Restraint|Level Flow|Netcode Diaries|Particles on a Budget|Pixel Lighting|Procedural Dungeons|Rules of Play Testing|Save Systems|Shaders Without Tears|Tilemaps",
    "Mathematics":"Curves You Can Hold|Counting Without Counting|Groups and Symmetry|Infinite Series|Knots, Loosely|Linear Maps|Mostly Primes|Probability at the Table|Proof as Conversation|Surfaces",
    "Art":"Colour Studies|Gesture in Ten Seconds|Light on Form","Thinking":"Maps and Territories|Second-Order Effects|The Outside View","Money":"Compounding, Slowly|Index Funds and Patience|Reading a Balance Sheet","3D":"Hard Surface Modelling|Topology for Faces","Architecture":"Rooms and Daylight|Stairs","Film":"Blocking a Scene|The Quiet Cut","Keepsakes":"Letters, 2019 to 2023|Passport and Papers","Talks":"One Slide, One Idea|Seed Deck Notes","Science":"Deep Ocean Weather|How Moss Works","Short Fiction":"The Lodger Upstairs","Not in a folder":"New document|Warranty booklet"};
  for(const f in small) for(const t of small[f].split('|')) if(out.filter(b=>b.f===f).length<FOLDERS.find(x=>x[0]===f)[1]) add(t,f,{k:/Weekends|Working Life|Short/.test(f)?'epub':'pdf'});
  const dt="Grids|Type|Colour|Icons|Interfaces|Forms|Motion|Layout|Posters|Signage|Accessibility|Wayfinding|Interaction|Prototypes|Dashboards|Letterforms|White Space".split('|'),df=[t=>t+" That Work",t=>"Thinking in "+t,t=>"The Craft of "+t,t=>"A Primer on "+t,t=>t+" in Detail",t=>"Better "+t];
  for(const [f,n,T,F] of [["Design",71,dt,df],["Computer Science",1400,topics,forms]]){let have=out.filter(b=>b.f===f).length;while(have<n){const t=pick(F)(pick(T));if(set.has(f+t))continue;set.add(f+t);add(t,f,{cached:r()<.05,k:f==="Computer Science"&&r()<.1?'epub':'pdf',broken:r()<.002});have++}}
  // Exactly 215 EPUBs
  let e=out.filter(b=>b.k==='epub').length;for(const b of out.slice(120)){if(e===215)break;if(e<215&&b.k==='pdf'){b.k='epub';b.page=false;b.file=b.file.replace(/pdf$/,'epub');e++}else if(e>215&&b.k==='epub'&&b.f==="Computer Science"){b.k='pdf';b.file=b.file.replace(/epub$/,'pdf');e--}}
  return out;
})();
