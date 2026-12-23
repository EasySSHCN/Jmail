import http from "node:http";
function httpGetJson(url){return new Promise((res,rej)=>{http.get(url,r=>{let b="";r.on("data",d=>b+=d);r.on("end",()=>res(JSON.parse(b)));}).on("error",rej);});}
const ts = await httpGetJson("http://127.0.0.1:9222/json");
console.log(JSON.stringify(ts.map(x=>({t:x.title,u:x.url}))));
