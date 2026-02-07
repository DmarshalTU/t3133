//! TV Dashboard UI
//!
//! Embedded HTML served at /ui — a dark-themed, auto-refreshing dashboard
//! designed to be displayed on a TV in the office. Big fonts, color-coded
//! status, sparkline charts, and rhythm stability bars.

/// The dashboard HTML, embedded in the binary at compile time.
pub const DASHBOARD_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>t3133</title>
<style>
*{margin:0;padding:0;box-sizing:border-box}
body{background:#0d1117;color:#e6edf3;font-family:-apple-system,'Segoe UI','Helvetica Neue',sans-serif;min-height:100vh}
header{display:flex;justify-content:space-between;align-items:center;padding:28px 48px;border-bottom:1px solid #21262d}
.logo{font-size:36px;font-weight:800;letter-spacing:3px;color:#58a6ff}
.logo span{color:#8b949e;font-weight:400;font-size:18px;margin-left:12px;letter-spacing:0}
.meta{text-align:right}
.clock{font-size:28px;font-family:'SF Mono','Fira Code',monospace;color:#e6edf3}
.stats{font-size:14px;color:#484f58;margin-top:4px}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(420px,1fr));gap:28px;padding:40px 48px}
.card{background:#161b22;border:1px solid #21262d;border-radius:16px;padding:32px;transition:border-color .3s}
.card:hover{border-color:#30363d}
.card-header{display:flex;justify-content:space-between;align-items:center;margin-bottom:16px}
.service-name{font-size:24px;font-weight:600;letter-spacing:.5px}
.channel-tag{font-size:13px;color:#58a6ff;background:rgba(88,166,255,.1);padding:2px 8px;border-radius:10px;margin-left:8px;font-weight:500}
.badge{padding:5px 14px;border-radius:20px;font-size:13px;font-weight:600;text-transform:uppercase;letter-spacing:1.5px}
.badge-active{background:rgba(63,185,80,.12);color:#3fb950;box-shadow:0 0 12px rgba(63,185,80,.15)}
.badge-quiet{background:rgba(210,153,34,.12);color:#d29922}
.badge-silent{background:rgba(248,81,73,.12);color:#f85149}
.rate-row{display:flex;align-items:baseline;gap:12px;margin:8px 0}
.rate{font-size:56px;font-weight:700;font-family:'SF Mono','Fira Code',monospace;line-height:1}
.rate-unit{font-size:16px;color:#484f58;font-weight:400}
.metrics{display:grid;grid-template-columns:1fr 1fr 1fr;gap:20px;margin-top:20px}
.metric-label{font-size:11px;color:#484f58;text-transform:uppercase;letter-spacing:1.5px;margin-bottom:4px}
.metric-value{font-size:22px;font-weight:600;font-family:'SF Mono',monospace}
.stability-track{width:100%;height:8px;background:#21262d;border-radius:4px;margin-top:20px;overflow:hidden}
.stability-fill{height:100%;border-radius:4px;transition:width .8s ease,background .5s}
.sparkline-wrap{margin-top:20px;height:48px;position:relative}
.sparkline-wrap svg{width:100%;height:100%}
.no-reading{color:#30363d;font-size:14px;font-style:italic;margin-top:16px}
.pulse{display:inline-block;width:8px;height:8px;border-radius:50%;margin-right:8px;vertical-align:middle}
.pulse-active{background:#3fb950;box-shadow:0 0 8px #3fb950;animation:pulse 2s infinite}
.pulse-quiet{background:#d29922}
.pulse-silent{background:#f85149}
@keyframes pulse{0%,100%{opacity:1}50%{opacity:.4}}
.empty{grid-column:1/-1;text-align:center;padding:80px 0;color:#30363d;font-size:20px}
</style>
</head>
<body>
<header>
  <div class="logo">t3133<span>event tempo</span></div>
  <div class="meta">
    <div class="clock" id="clock"></div>
    <div class="stats" id="stats"></div>
  </div>
</header>
<div class="grid" id="grid"></div>
<script>
function fmt(n){if(n==null)return'\u2014';return Math.round(n).toLocaleString()}
function parseName(n){const i=n.indexOf(':');if(i===-1)return{svc:n,ch:null};return{svc:n.substring(0,i),ch:n.substring(i+1)}}
function fmtDec(n,d){if(n==null)return'\u2014';return n.toFixed(d)}
function statusColor(s){return s==='active'?'#3fb950':s==='quiet'?'#d29922':'#f85149'}

function updateClock(){
  const d=new Date();
  document.getElementById('clock').textContent=d.toLocaleTimeString([],{hour:'2-digit',minute:'2-digit',second:'2-digit'});
}
setInterval(updateClock,1000);
updateClock();

function sparkline(rates,color){
  if(!rates||rates.length<2)return'';
  const h=48,w=300;
  const max=Math.max(...rates),min=Math.min(...rates);
  const range=max-min||1;
  const pts=rates.map((r,i)=>{
    const x=(i/(rates.length-1))*w;
    const y=h-((r-min)/range)*(h-8)-4;
    return x+','+y;
  }).join(' ');
  // gradient area
  const last=rates.length-1;
  const area=pts+' '+w+','+h+' 0,'+h;
  return `<div class="sparkline-wrap">
    <svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">
      <defs><linearGradient id="g-${color.replace('#','')}" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="${color}" stop-opacity="0.3"/>
        <stop offset="100%" stop-color="${color}" stop-opacity="0.02"/>
      </linearGradient></defs>
      <polygon points="${area}" fill="url(#g-${color.replace('#','')})" />
      <polyline points="${pts}" fill="none" stroke="${color}" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round"/>
    </svg>
  </div>`;
}

async function refresh(){
  try{
    const r=await fetch('/api/dashboard');
    const d=await r.json();
    render(d);
  }catch(e){console.error(e)}
}

function render(data){
  const grid=document.getElementById('grid');
  const stats=document.getElementById('stats');

  stats.textContent=data.total_readings+' readings stored';

  if(!data.services||data.services.length===0){
    grid.innerHTML='<div class="empty">Waiting for pings\u2026</div>';
    return;
  }

  grid.innerHTML='';
  data.services.forEach(svc=>{
    const c=document.createElement('div');
    c.className='card';
    const lr=svc.latest_reading;
    const rate=lr?fmt(lr.rate):'\u2014';
    const stab=lr?lr.rhythm_stability:0;
    const stabPct=(stab*100).toFixed(1);
    const stabCol=stab>0.9?'#3fb950':stab>0.7?'#d29922':'#f85149';
    const avgGap=lr?fmtDec(lr.avg_gap_secs,3)+'s':'\u2014';
    const pings=lr?lr.pings_in_window:'\u2014';
    const period=lr?(lr.period_secs===3600?'/hr':lr.period_secs===60?'/min':'/'+lr.period_secs+'s'):'/hr';
    const sc=statusColor(svc.status);
    const chrono=svc.has_chronograph?(svc.is_measuring?'Measuring':'Active'):'Off';
    const chronoCol=svc.has_chronograph?'#58a6ff':'#30363d';

    let spark='';
    if(svc.recent_rates&&svc.recent_rates.length>1){
      spark=sparkline(svc.recent_rates,sc);
    }else if(!lr){
      spark='<div class="no-reading">No readings yet \u2014 set a chronograph to measure</div>';
    }

    c.innerHTML=`
      <div class="card-header">
        <div><span class="pulse pulse-${svc.status}"></span><span class="service-name">${(()=>{const p=parseName(svc.name);return p.ch?p.svc+'<span class="channel-tag">'+p.ch+'</span>':p.svc})()}</span></div>
        <span class="badge badge-${svc.status}">${svc.status}</span>
      </div>
      <div class="rate-row">
        <span class="rate">${rate}</span>
        <span class="rate-unit">events ${period}</span>
      </div>
      <div class="metrics">
        <div>
          <div class="metric-label">Avg Gap</div>
          <div class="metric-value">${avgGap}</div>
        </div>
        <div>
          <div class="metric-label">Pings</div>
          <div class="metric-value">${pings}</div>
        </div>
        <div>
          <div class="metric-label">Chrono</div>
          <div class="metric-value" style="color:${chronoCol}">${chrono}</div>
        </div>
      </div>
      <div class="stability-track">
        <div class="stability-fill" style="width:${stabPct}%;background:${stabCol}"></div>
      </div>
      <div style="display:flex;justify-content:space-between;margin-top:6px">
        <span style="font-size:11px;color:#484f58">STABILITY</span>
        <span style="font-size:13px;font-family:monospace;color:${stabCol}">${stabPct}%</span>
      </div>
      ${spark}
    `;
    grid.appendChild(c);
  });
}

refresh();
setInterval(refresh,5000);
</script>
</body>
</html>"##;
