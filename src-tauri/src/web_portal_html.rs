//! Ultra-Advanced Eyecandy LAN Web Companion UI (`web_portal_html.rs`).
//!
//! Pure self-contained HTML5/CSS3/Canvas2D single-page app (zero external CDN dependencies,
//! works 100% offline over LAN) featuring:
//! - Sticky frosted-glass header with always-visible Logout button & live Now-Playing indicator
//! - Hero Row: Now-Playing / System Identity + 3 Animated Neon SVG Radial Gauges (CPU, GPU, Dual RAM/VRAM)
//! - 60fps Glow-Canvas Real-Time Telemetry Studio (`30s / 60s / 2m / 5m`, MIN/AVG/MAX/LIVE stats,
//!   time-axis ticks, right-edge value tags, pulsing radar tip, floating hover crosshair tooltip)
//!   covering Temperatures/Wattage, System Load & Memory, CPU/GPU/VRAM Clocks, and Live FPS/1%/0.1%/Frametime
//! - Live Per-Core CPU Equalizer Matrix (individual core % + GHz clock speed)
//! - Hardware Sensors & Fans, Live Top Processes, Drives, Controllers & Save Vault
//! - Remote Control Deck (Volume, Mute, Mic Mute, Audio Output Switcher, Screenshot/Replay, Power)
//! - Live Remote Security & Activity Timeline
//! - Searchable/Sortable Game Library with Remote Launch / Stop
//! - PrimeTorrent Remote with In-Game Pause / ISO Status Banner & Default-Checked File Delete
//! - Local + Save Vault Media Gallery with Custom Console Video Player & Zoomable Photo Lightbox

use crate::models::WebPortalSettings;

pub fn build_portal_html(cfg: &WebPortalSettings, lang: &str, authed: bool) -> String {
    let is_hu = lang == "hu";
    let allow_torrents = cfg.allow_torrents;
    let allow_media = cfg.allow_media;
    let allow_stream = cfg.allow_live_stream;
    let has_password = !cfg.password.trim().is_empty();
    let default_user = if cfg.username.trim().is_empty() {
        "admin"
    } else {
        cfg.username.trim()
    }
    .replace(['"', '<', '>', '&'], "");

    format!(
        r##"<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover" />
<title>PrimeStation Web Companion</title>
<style>
  :root {{
    --bg:#040712;
    --card:linear-gradient(155deg,rgba(17,27,52,.86),rgba(9,15,32,.9));
    --card-flat:rgba(12,20,40,.84);
    --border:rgba(148,197,255,.14);
    --border-hi:rgba(56,189,248,.38);
    --sky:#38bdf8;
    --cyan:#22d3ee;
    --emerald:#34d399;
    --amber:#fbbf24;
    --orange:#fb923c;
    --rose:#fb7185;
    --violet:#a78bfa;
    --pink:#f472b6;
    --text:#f8fafc;
    --muted:#8fa3c4;
  }}
  * {{ box-sizing:border-box; }}
  html {{ scroll-behavior:smooth; }}
  body {{
    margin:0;
    font-family:Inter,system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;
    background:
      radial-gradient(1100px 580px at 14% -8%,rgba(14,165,233,.22),transparent 62%),
      radial-gradient(900px 520px at 88% 4%,rgba(139,92,246,.17),transparent 60%),
      radial-gradient(800px 500px at 50% 105%,rgba(16,185,129,.12),transparent 65%),
      var(--bg);
    color:var(--text);
    min-height:100vh;
    -webkit-font-smoothing:antialiased;
  }}
  /* Subtle grid overlay for cockpit feel */
  body::before {{
    content:"";
    position:fixed;
    inset:0;
    pointer-events:none;
    background-image:linear-gradient(rgba(148,197,255,.028) 1px,transparent 1px),linear-gradient(90deg,rgba(148,197,255,.028) 1px,transparent 1px);
    background-size:48px 48px;
    mask-image:radial-gradient(ellipse at 50% 15%,black 25%,transparent 78%);
    z-index:0;
  }}

  /* Sticky Frosted Top Navigation */
  .topbar {{
    position:sticky;
    top:0;
    z-index:60;
    background:rgba(5,9,22,.78);
    backdrop-filter:blur(22px) saturate(160%);
    -webkit-backdrop-filter:blur(22px) saturate(160%);
    border-bottom:1px solid rgba(148,197,255,.12);
  }}
  .topbar-inner {{
    max-width:min(1760px,96vw);
    margin:0 auto;
    padding:12px 18px;
    display:flex;
    align-items:center;
    justify-content:space-between;
    gap:12px;
    flex-wrap:wrap;
  }}
  .wrap {{
    position:relative;
    z-index:1;
    max-width:min(1760px,96vw);
    margin:0 auto;
    padding:20px 18px 80px;
  }}

  .brand {{
    display:flex;
    align-items:center;
    gap:10px;
    font-weight:900;
    font-size:1.08rem;
    letter-spacing:-.01em;
  }}
  .brand-emblem {{
    width:34px;
    height:34px;
    border-radius:11px;
    background:linear-gradient(135deg,rgba(56,189,248,.28),rgba(99,102,241,.32));
    border:1px solid rgba(125,211,252,.42);
    display:grid;
    place-items:center;
    box-shadow:0 0 20px rgba(56,189,248,.26);
  }}
  .dot {{
    width:9px;
    height:9px;
    border-radius:999px;
    background:var(--emerald);
    box-shadow:0 0 12px var(--emerald);
    animation:pulseDot 2.2s ease-in-out infinite;
  }}
  @keyframes pulseDot {{
    0%,100% {{ transform:scale(1); opacity:1; }}
    50% {{ transform:scale(1.3); opacity:.6; }}
  }}
  .live-pill {{
    display:inline-flex;
    align-items:center;
    gap:7px;
    padding:5px 12px;
    border-radius:999px;
    font-size:.75rem;
    font-weight:800;
    background:rgba(16,185,129,.16);
    border:1px solid rgba(52,211,153,.42);
    color:#a7f3d0;
    box-shadow:0 0 18px rgba(16,185,129,.16);
  }}
  .live-pill.idle {{
    background:rgba(255,255,255,.05);
    border-color:var(--border);
    color:var(--muted);
    box-shadow:none;
  }}

  .nav-pills {{
    display:flex;
    align-items:center;
    gap:5px;
    padding:4px;
    border-radius:999px;
    background:rgba(255,255,255,.045);
    border:1px solid var(--border);
    flex-wrap:wrap;
  }}
  .btn {{
    border:1px solid var(--border);
    background:rgba(255,255,255,.07);
    color:var(--text);
    border-radius:999px;
    padding:7px 14px;
    font-weight:700;
    font-size:.8rem;
    cursor:pointer;
    transition:all .18s cubic-bezier(.22,1,.36,1);
    text-decoration:none;
    display:inline-flex;
    align-items:center;
    gap:6px;
    white-space:nowrap;
  }}
  .btn:hover {{ background:rgba(255,255,255,.15); border-color:rgba(148,197,255,.32); transform:translateY(-1px); }}
  .btn:active {{ transform:scale(.97); }}
  .nav-pills .btn {{ border-color:transparent; background:transparent; color:var(--muted); }}
  .nav-pills .btn:hover {{ color:#fff; background:rgba(255,255,255,.08); transform:none; }}
  .btn.active,.btn.primary {{
    background:linear-gradient(135deg,#fff,#dbeafe);
    color:#030712;
    border-color:#fff;
    box-shadow:0 6px 20px rgba(56,189,248,.26);
  }}
  .btn.sky {{
    background:linear-gradient(135deg,#38bdf8,#0ea5e9);
    color:#020617;
    border-color:#7dd3fc;
    box-shadow:0 6px 20px rgba(56,189,248,.28);
  }}
  .btn.danger {{
    background:rgba(251,113,133,.14);
    color:#fecdd3;
    border-color:rgba(251,113,133,.36);
  }}
  .btn.danger:hover {{ background:rgba(251,113,133,.28); border-color:rgba(251,113,133,.65); color:#fff; }}

  /* Glass Panels */
  .glass {{
    background:var(--card);
    border:1px solid var(--border);
    border-radius:24px;
    padding:18px 20px;
    backdrop-filter:blur(18px);
    box-shadow:0 22px 50px -22px rgba(0,0,0,.8), inset 0 1px 0 rgba(255,255,255,.07);
  }}
  .sec-label {{
    display:flex;
    align-items:center;
    justify-content:space-between;
    gap:10px;
    margin-bottom:12px;
    flex-wrap:wrap;
  }}
  .sec-label h2 {{
    margin:0;
    font-size:.8rem;
    font-weight:800;
    text-transform:uppercase;
    letter-spacing:.12em;
    color:#93c5fd;
    display:inline-flex;
    align-items:center;
    gap:8px;
  }}

  /* 12-Col Hero Row */
  .hero-row {{
    display:grid;
    grid-template-columns:minmax(0,6.4fr) minmax(0,5.6fr);
    gap:16px;
    margin-bottom:14px;
  }}
  @media (max-width:1160px) {{ .hero-row {{ grid-template-columns:1fr; }} }}

  /* Always-Visible Exact Hardware Specification Bar */
  .hw-spec-bar {{
    display:grid;
    grid-template-columns:repeat(4,minmax(0,1fr));
    gap:12px;
    margin-bottom:16px;
  }}
  @media (max-width:1120px) {{ .hw-spec-bar {{ grid-template-columns:repeat(2,minmax(0,1fr)); }} }}
  @media (max-width:580px) {{ .hw-spec-bar {{ grid-template-columns:1fr; }} }}
  .hw-spec-item {{
    background:linear-gradient(155deg,rgba(12,21,42,.88),rgba(6,11,24,.94));
    border:1px solid rgba(148,197,255,.15);
    border-radius:18px;
    padding:12px 15px;
    display:flex;
    align-items:center;
    gap:12px;
    min-width:0;
    box-shadow:0 12px 30px -18px rgba(0,0,0,.8), inset 0 1px 0 rgba(255,255,255,.06);
  }}
  .hw-spec-ico {{
    width:38px;
    height:38px;
    border-radius:12px;
    display:grid;
    place-items:center;
    font-size:1.1rem;
    flex-shrink:0;
    background:rgba(56,189,248,.13);
    border:1px solid rgba(56,189,248,.28);
  }}
  .hw-spec-ico.gpu {{ background:rgba(52,211,153,.13); border-color:rgba(52,211,153,.28); }}
  .hw-spec-ico.ram {{ background:rgba(167,139,250,.13); border-color:rgba(167,139,250,.28); }}
  .hw-spec-ico.sys {{ background:rgba(251,191,36,.12); border-color:rgba(251,191,36,.26); }}
  .hw-spec-body {{ min-width:0; flex:1; }}
  .hw-spec-lbl {{ font-size:.63rem; font-weight:800; text-transform:uppercase; letter-spacing:.09em; color:var(--muted); margin-bottom:2px; }}
  .hw-spec-val {{ font-size:.87rem; font-weight:800; color:#f8fafc; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .hw-spec-sub {{ font-size:.71rem; color:#94a3b8; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; margin-top:2px; font-variant-numeric:tabular-nums; }}

  .hero-now {{
    position:relative;
    border-radius:24px;
    overflow:hidden;
    border:1px solid rgba(56,189,248,.28);
    background:linear-gradient(135deg,rgba(14,34,68,.92),rgba(8,14,30,.96));
    min-height:208px;
    display:flex;
    align-items:stretch;
    box-shadow:0 24px 55px -24px rgba(0,0,0,.85), inset 0 1px 0 rgba(255,255,255,.08);
  }}
  .hero-bg {{ position:absolute; inset:0; width:100%; height:100%; object-fit:cover; opacity:.3; filter:blur(2px) saturate(1.25); pointer-events:none; }}
  .hero-now-inner {{
    position:relative;
    z-index:2;
    width:100%;
    padding:22px;
    display:flex;
    flex-direction:column;
    justify-content:space-between;
    gap:16px;
    background:linear-gradient(110deg,rgba(4,7,18,.92) 0%,rgba(4,7,18,.68) 55%,rgba(4,7,18,.88) 100%);
  }}
  .hero-cover {{ width:78px; height:78px; border-radius:16px; object-fit:cover; border:1px solid rgba(255,255,255,.24); flex-shrink:0; background:#0b1224; box-shadow:0 12px 26px rgba(0,0,0,.55); }}
  .fps-strip {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(84px,1fr)); gap:8px; }}
  .fps-box {{
    background:rgba(3,7,18,.72);
    border:1px solid rgba(255,255,255,.11);
    border-radius:15px;
    padding:9px 10px;
    text-align:center;
    backdrop-filter:blur(8px);
  }}
  .fps-box small {{ display:block; font-size:.63rem; font-weight:700; text-transform:uppercase; letter-spacing:.09em; color:var(--muted); margin-bottom:2px; }}
  .fps-box strong {{ font-size:1.28rem; font-weight:900; font-variant-numeric:tabular-nums; }}

  /* 4 Crisp Single-Ring Radial Neon Gauges (Zero Overlap!) */
  .gauges-card {{
    display:grid;
    grid-template-columns:repeat(4,minmax(0,1fr));
    gap:9px;
    align-items:stretch;
    padding:14px 12px;
  }}
  @media (max-width:680px) {{ .gauges-card {{ grid-template-columns:repeat(2,minmax(0,1fr)); }} }}
  .gauge-item {{
    display:flex;
    flex-direction:column;
    align-items:center;
    justify-content:center;
    gap:8px;
    padding:12px 6px;
    border-radius:18px;
    background:rgba(3,7,18,.5);
    border:1px solid rgba(255,255,255,.07);
    min-width:0;
  }}
  .gauge-ring {{ position:relative; width:96px; height:96px; display:grid; place-items:center; }}
  .gauge-ring svg {{ width:96px; height:96px; transform:rotate(-90deg); overflow:visible; }}
  .gauge-track {{ fill:none; stroke:rgba(255,255,255,.09); stroke-width:7.5; }}
  .gauge-arc {{ fill:none; stroke-width:7.5; stroke-linecap:round; transition:stroke-dashoffset .55s cubic-bezier(.22,1,.36,1), stroke .35s; }}
  .gauge-center {{ position:absolute; text-align:center; line-height:1.15; pointer-events:none; }}
  .gauge-center strong {{ display:block; font-size:1.12rem; font-weight:900; font-variant-numeric:tabular-nums; }}
  .gauge-center small {{ display:block; font-size:.6rem; font-weight:800; text-transform:uppercase; letter-spacing:.09em; color:var(--muted); margin-top:2px; }}
  .gauge-foot {{ font-size:.69rem; font-weight:700; color:#cbd5e1; font-variant-numeric:tabular-nums; text-align:center; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; max-width:100%; }}

  /* Advanced Real-Time Chart Studio */
  .rt-studio {{ margin-bottom:16px; }}
  .rt-toolbar {{ display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; margin-bottom:16px; }}
  .seg {{ display:inline-flex; gap:3px; padding:3px; border-radius:999px; background:rgba(3,7,18,.68); border:1px solid var(--border); flex-wrap:wrap; }}
  .seg .btn {{ padding:5px 11px; font-size:.73rem; border-color:transparent; background:transparent; color:var(--muted); }}
  .seg .btn:hover {{ color:#fff; background:rgba(255,255,255,.08); transform:none; }}
  .seg .btn.active {{ background:#fff; color:#020617; box-shadow:0 3px 12px rgba(56,189,248,.25); }}

  .rt-grid {{ display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:16px; }}
  .rt-grid.single {{ grid-template-columns:1fr; }}
  @media (max-width:920px) {{ .rt-grid {{ grid-template-columns:1fr; }} }}
  .rt-panel {{
    background:linear-gradient(180deg,rgba(7,13,30,.92),rgba(3,7,18,.96));
    border:1px solid rgba(148,197,255,.14);
    border-radius:22px;
    padding:16px 18px 14px;
    display:flex;
    flex-direction:column;
    gap:10px;
    position:relative;
    transition:border-color .22s, box-shadow .22s;
    box-shadow:inset 0 1px 0 rgba(255,255,255,.05);
  }}
  .rt-panel:hover {{ border-color:rgba(56,189,248,.38); box-shadow:0 16px 36px -22px rgba(14,165,233,.45), inset 0 1px 0 rgba(255,255,255,.07); }}
  .rt-phead {{ display:flex; flex-direction:column; gap:8px; }}
  .rt-phead-top {{ display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; }}
  .rt-ptitle {{ font-size:.86rem; font-weight:800; letter-spacing:.02em; color:#f1f5f9; display:flex; align-items:center; gap:7px; white-space:nowrap; }}
  .rt-stats-row {{
    display:flex;
    gap:12px;
    flex-wrap:wrap;
    font-size:.69rem;
    font-weight:700;
    font-variant-numeric:tabular-nums;
    color:#94a3b8;
    padding:6px 10px;
    border-radius:11px;
    background:rgba(255,255,255,.032);
    border:1px solid rgba(255,255,255,.05);
    min-height:26px;
    align-items:center;
  }}
  .rt-legend {{ display:flex; gap:6px; flex-wrap:wrap; align-items:center; font-size:.71rem; font-weight:800; font-variant-numeric:tabular-nums; }}
  .leg-chip {{ display:inline-flex; align-items:center; gap:5px; padding:3px 9px; border-radius:999px; background:rgba(255,255,255,.06); border:1px solid rgba(255,255,255,.11); white-space:nowrap; }}
  .leg-chip strong {{ display:inline-block; min-width:30px; text-align:right; }}
  .rt-canvas {{ width:100%; height:204px; display:block; border-radius:13px; cursor:crosshair; touch-action:pan-y; background:rgba(2,6,16,.46); }}
  .rt-grid.single .rt-canvas {{ height:320px; }}
  .rt-tip {{
    position:absolute;
    top:54px;
    left:56px;
    pointer-events:none;
    background:rgba(4,9,22,.94);
    border:1px solid rgba(56,189,248,.45);
    border-radius:12px;
    padding:7px 11px;
    font-size:.73rem;
    font-variant-numeric:tabular-nums;
    color:#f8fafc;
    display:none;
    z-index:8;
    box-shadow:0 10px 28px rgba(0,0,0,.72);
    backdrop-filter:blur(10px);
  }}
  .rt-tip.show {{ display:block; }}

  /* Per-Core CPU Equalizer Matrix */
  .core-grid {{
    display:grid;
    grid-template-columns:repeat(auto-fill,minmax(54px,1fr));
    gap:8px;
    margin-top:6px;
  }}
  .core-col {{
    background:rgba(255,255,255,.04);
    border:1px solid rgba(255,255,255,.08);
    border-radius:12px;
    padding:7px 5px 6px;
    display:flex;
    flex-direction:column;
    align-items:center;
    gap:4px;
  }}
  .core-bar-bg {{
    width:16px;
    height:58px;
    border-radius:999px;
    background:rgba(255,255,255,.08);
    overflow:hidden;
    display:flex;
    align-items:flex-end;
  }}
  .core-bar-fill {{
    width:100%;
    border-radius:999px;
    transition:height .4s ease, background .4s ease;
  }}
  .core-id {{ font-size:.64rem; font-weight:800; color:var(--muted); }}
  .core-val {{ font-size:.68rem; font-weight:800; font-variant-numeric:tabular-nums; color:#e2e8f0; }}
  .core-ghz {{ font-size:.61rem; color:#7dd3fc; font-variant-numeric:tabular-nums; }}

  /* 3-Col Hardware & 2-Col Control Grids (locked min-heights so nothing jumps!) */
  .grid-3 {{ display:grid; grid-template-columns:repeat(3,minmax(0,1fr)); gap:16px; margin-bottom:16px; align-items:stretch; }}
  .grid-2 {{ display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:16px; margin-bottom:16px; align-items:stretch; }}
  .grid-3 > .glass {{ min-height:300px; }}
  .grid-2 > .glass {{ min-height:268px; }}
  @media (max-width:1060px) {{ .grid-3 {{ grid-template-columns:repeat(2,minmax(0,1fr)); }} }}
  @media (max-width:760px) {{ .grid-3,.grid-2 {{ grid-template-columns:1fr; }} }}

  .sensor-chip-grid {{ display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:8px; }}
  .sensor-chip {{
    padding:9px 11px;
    border-radius:13px;
    background:rgba(3,7,18,.52);
    border:1px solid rgba(255,255,255,.07);
    display:flex;
    align-items:center;
    justify-content:space-between;
    gap:6px;
    font-size:.77rem;
  }}
  .sensor-chip span:first-child {{ color:var(--muted); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }}
  .sensor-chip strong {{ font-variant-numeric:tabular-nums; }}

  .proc-row {{
    display:grid;
    grid-template-columns:minmax(0,1fr) auto auto;
    align-items:center;
    gap:10px;
    padding:8px 11px;
    border-radius:12px;
    background:rgba(3,7,18,.48);
    border:1px solid rgba(255,255,255,.06);
    font-size:.78rem;
  }}
  .proc-name {{ font-weight:700; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}

  .meter {{ height:7px; background:rgba(255,255,255,.09); border-radius:999px; overflow:hidden; }}
  .meter>div {{ height:100%; border-radius:999px; transition:width .4s ease; }}
  .kv-row {{ display:flex; justify-content:space-between; gap:8px; font-size:.79rem; color:#cbd5e1; }}
  .kv-row span:first-child {{ color:var(--muted); }}

  /* Library, Torrents, Media */
  .banner {{ border-radius:18px; padding:14px 18px; margin-bottom:16px; display:flex; align-items:center; gap:12px; font-size:.86rem; font-weight:600; border:1px solid rgba(251,191,36,.38); background:rgba(251,191,36,.12); color:#fef3c7; }}
  .banner.info {{ border-color:rgba(56,189,248,.38); background:rgba(56,189,248,.12); color:#e0f2fe; }}
  .lib-grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(195px,1fr)); gap:14px; }}
  .g-card {{ background:rgba(9,14,28,.88); border:1px solid var(--border); border-radius:18px; overflow:hidden; cursor:pointer; transition:.2s; display:flex; flex-direction:column; }}
  .g-card:hover {{ transform:translateY(-3px); border-color:rgba(56,189,248,.52); box-shadow:0 16px 34px rgba(0,0,0,.6); }}
  .g-card.running {{ border-color:var(--emerald); box-shadow:0 0 0 1px var(--emerald),0 14px 32px rgba(16,185,129,.22); }}
  .g-art {{ aspect-ratio:1/1; background:#0b1224; position:relative; overflow:hidden; display:flex; align-items:center; justify-content:center; }}
  .g-art img {{ width:100%; height:100%; object-fit:cover; }}
  .g-body {{ padding:11px 12px; display:flex; flex-direction:column; gap:4px; flex:1; }}
  .g-title {{ font-weight:800; font-size:.88rem; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .g-meta {{ font-size:.73rem; color:var(--muted); display:flex; justify-content:space-between; gap:6px; }}
  .tag-row {{ display:flex; flex-wrap:wrap; gap:5px; margin-top:4px; }}
  .tag {{ font-size:.66rem; font-weight:700; padding:2px 8px; border-radius:999px; background:rgba(255,255,255,.08); border:1px solid rgba(255,255,255,.12); color:#e2e8f0; }}
  .tag.fps {{ background:rgba(52,211,153,.16); border-color:rgba(52,211,153,.35); color:#6ee7b7; }}
  .tag.run {{ background:rgba(16,185,129,.92); border-color:#34d399; color:#022c22; }}

  input[type=text],input[type=password],select {{
    width:100%;
    background:rgba(3,7,18,.68);
    border:1px solid var(--border);
    color:#fff;
    border-radius:14px;
    padding:10px 14px;
    font-size:.86rem;
    outline:none;
    transition:.18s;
  }}
  input:focus,select:focus {{ border-color:var(--sky); box-shadow:0 0 0 3px rgba(56,189,248,.16); }}
  .row {{ display:flex; gap:10px; flex-wrap:wrap; align-items:center; }}
  .stats {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(145px,1fr)); gap:10px; margin-bottom:16px; }}
  .stat {{ background:rgba(3,7,18,.55); border:1px solid var(--border); border-radius:18px; padding:13px 15px; }}
  .stat small {{ display:block; color:var(--muted); font-size:.68rem; font-weight:700; text-transform:uppercase; letter-spacing:.08em; margin-bottom:2px; }}
  .stat strong {{ font-size:1.18rem; font-variant-numeric:tabular-nums; }}
  .dropzone {{ border:1.5px dashed rgba(56,189,248,.4); background:rgba(56,189,248,.06); border-radius:16px; padding:14px; display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; transition:.18s; }}
  .dropzone.drag {{ background:rgba(56,189,248,.18); border-color:#38bdf8; }}
  .t-item {{ background:rgba(12,20,40,.74); border:1px solid var(--border); border-radius:18px; padding:15px; margin-bottom:10px; }}
  .pill {{ padding:3px 9px; border-radius:999px; font-size:.69rem; font-weight:800; border:1px solid var(--border); background:rgba(255,255,255,.06); }}
  .pill.dl {{ color:#7dd3fc; border-color:rgba(56,189,248,.38); background:rgba(56,189,248,.14); }}
  .pill.seed {{ color:#6ee7b7; border-color:rgba(52,211,153,.38); background:rgba(52,211,153,.14); }}
  .pill.pause {{ color:#fcd34d; border-color:rgba(251,191,36,.38); background:rgba(251,191,36,.12); }}
  .pill.hot {{ color:#fda4af; border-color:rgba(251,113,133,.4); background:rgba(251,113,133,.16); }}
  .bar {{ height:7px; background:rgba(255,255,255,.1); border-radius:999px; overflow:hidden; margin:9px 0; }}
  .bar>div {{ height:100%; background:linear-gradient(90deg,#38bdf8,#34d399); border-radius:999px; transition:width .35s; }}
  /* Huge Responsive Media Gallery Cards (Default: Large 2-col showcase, adapts cleanly to any screen!) */
  .grid {{ display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:22px; }}
  .grid.size-m {{ grid-template-columns:repeat(auto-fill,minmax(380px,1fr)); gap:18px; }}
  .grid.size-xl {{ grid-template-columns:1fr; gap:26px; max-width:1280px; margin:0 auto; }}
  @media (min-width:1850px) {{ .grid:not(.size-xl):not(.size-m) {{ grid-template-columns:repeat(3,minmax(0,1fr)); }} }}
  @media (max-width:920px) {{ .grid,.grid.size-m {{ grid-template-columns:1fr; gap:16px; }} }}

  /* Boot Preloader & Connection Interrupted Overlays */
  .boot-preloader {{ position:fixed; inset:0; z-index:200; background:radial-gradient(circle at 50% 40%,rgba(14,165,233,.18),rgba(4,7,18,.98) 68%); backdrop-filter:blur(26px); display:flex; flex-direction:column; align-items:center; justify-content:center; gap:18px; transition:opacity .45s cubic-bezier(.22,1,.36,1),visibility .45s; }}
  .boot-preloader.done {{ opacity:0; visibility:hidden; pointer-events:none; }}
  .ps-orb-ring {{ position:relative; width:82px; height:82px; display:grid; place-items:center; }}
  .ps-orb-ring::before {{ content:""; position:absolute; inset:0; border-radius:999px; border:2.5px solid rgba(56,189,248,.16); border-top-color:#38bdf8; border-right-color:#34d399; animation:psSpin .95s cubic-bezier(.55,.2,.45,.85) infinite; }}
  .ps-orb-ring::after {{ content:""; position:absolute; inset:8px; border-radius:999px; border:1.5px solid rgba(167,139,250,.18); border-bottom-color:#a78bfa; animation:psSpin 1.6s linear infinite reverse; }}
  @keyframes psSpin {{ to {{ transform:rotate(360deg); }} }}
  .boot-bar {{ width:210px; height:4px; border-radius:999px; background:rgba(255,255,255,.1); overflow:hidden; position:relative; }}
  .boot-bar::after {{ content:""; position:absolute; inset:0; width:45%; border-radius:999px; background:linear-gradient(90deg,#38bdf8,#34d399,#a78bfa); animation:bootSlide 1.2s ease-in-out infinite; }}
  @keyframes bootSlide {{ 0% {{ transform:translateX(-110%); }} 100% {{ transform:translateX(240%); }} }}

  .conn-overlay {{ position:fixed; inset:0; z-index:180; background:rgba(3,7,18,.86); backdrop-filter:blur(22px); display:none; align-items:center; justify-content:center; padding:20px; }}
  .conn-overlay.show {{ display:flex; }}
  .conn-card {{ width:min(440px,94vw); text-align:center; background:var(--card); border:1px solid rgba(251,191,36,.35); border-radius:26px; padding:28px 24px; box-shadow:0 30px 80px rgba(0,0,0,.85); display:flex; flex-direction:column; align-items:center; gap:14px; }}
  .radar-pulse {{ position:relative; width:64px; height:64px; border-radius:999px; background:rgba(251,191,36,.15); border:1.5px solid rgba(251,191,36,.55); display:grid; place-items:center; font-size:1.55rem; }}
  .radar-pulse::after {{ content:""; position:absolute; inset:-10px; border-radius:999px; border:2px solid rgba(251,191,36,.45); animation:radarWave 1.6s ease-out infinite; }}
  @keyframes radarWave {{ 0% {{ transform:scale(.85); opacity:.9; }} 100% {{ transform:scale(1.45); opacity:0; }} }}

  /* Live Screen Stream & Remote Gamepad Stage */
  .stream-stage {{ position:relative; width:100%; aspect-ratio:16/9; max-height:76vh; background:#02050c; border:1px solid rgba(56,189,248,.32); border-radius:22px; overflow:hidden; display:flex; align-items:center; justify-content:center; box-shadow:0 28px 70px rgba(0,0,0,.82); cursor:default; }}
  .stream-stage.live-playing.hide-cursor, .stream-stage.live-playing.hide-cursor * {{ cursor:none !important; }}
  .kbd-hint {{ font-size:.62rem; font-weight:800; letter-spacing:.04em; opacity:.82; padding:1px 5px; border-radius:5px; background:rgba(255,255,255,.12); border:1px solid rgba(255,255,255,.18); }}
  .stream-stage video {{ width:100%; height:100%; object-fit:contain; background:#000; display:block; }}
  .stream-stage-loader {{ position:absolute; inset:0; z-index:5; background:rgba(2,6,16,.84); backdrop-filter:blur(14px); display:none; flex-direction:column; align-items:center; justify-content:center; gap:12px; text-align:center; padding:20px; }}
  .stream-stage-loader.show {{ display:flex; }}
  .stream-diag-strip {{ margin-top:12px; padding:12px 14px; border-radius:18px; background:rgba(3,7,18,.68); border:1px solid rgba(148,197,255,.13); display:flex; flex-direction:column; gap:10px; }}
  .dot.warn-dot {{ width:19px; height:19px; border-radius:999px; background:linear-gradient(135deg,#fbbf24,#f97316); color:#0b1120; box-shadow:0 0 14px rgba(251,191,36,.85); display:inline-flex; align-items:center; justify-content:center; font-size:.76rem; font-weight:900; line-height:1; animation:pulse 1.2s infinite; }}
  .stream-lowfps-banner {{ display:none; align-items:center; gap:9px; margin-bottom:10px; padding:7px 12px; border-radius:12px; background:linear-gradient(90deg,rgba(245,158,11,.14),rgba(234,88,12,.08)); border:1px solid rgba(251,191,36,.34); color:#fde68a; font-size:.76rem; font-weight:600; line-height:1.4; }}
  .stream-lowfps-banner.show {{ display:flex; }}
  .stream-lowfps-ico {{ width:18px; height:18px; border-radius:999px; background:rgba(251,191,36,.22); border:1px solid rgba(251,191,36,.6); color:#fbbf24; display:inline-flex; align-items:center; justify-content:center; font-size:.72rem; font-weight:900; flex-shrink:0; }}
  .lang-switch {{ display:inline-flex; padding:2px; border-radius:999px; background:rgba(255,255,255,.06); border:1px solid rgba(148,197,255,.18); gap:2px; }}
  .lang-switch button {{ border:0; background:transparent; color:var(--muted); border-radius:999px; padding:4px 9px; font-size:.7rem; font-weight:900; letter-spacing:.05em; cursor:pointer; transition:.15s; }}
  .lang-switch button:hover {{ color:#fff; }}
  .lang-switch button.active {{ background:linear-gradient(135deg,#38bdf8,#0ea5e9); color:#020617; }}
  .stream-kpi-row {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(125px,1fr)); gap:8px; }}
  .stream-kpi {{ padding:8px 11px; border-radius:12px; background:rgba(15,23,42,.58); border:1px solid rgba(148,197,255,.1); }}
  .stream-kpi small {{ display:block; font-size:.63rem; font-weight:800; letter-spacing:.08em; text-transform:uppercase; color:var(--muted); }}
  .stream-kpi strong {{ font-size:.98rem; font-weight:900; font-variant-numeric:tabular-nums; }}
  canvas#ls-diag-cv {{ width:100%; height:112px; display:block; border-radius:10px; background:rgba(2,6,16,.55); }}
  .stream-ctrl-grid {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(160px,1fr)); gap:12px; align-items:end; }}
  .gp-touch-bar {{ display:flex; gap:8px; flex-wrap:wrap; align-items:center; justify-content:space-between; padding-top:10px; border-top:1px solid rgba(148,197,255,.12); }}
  .m-card {{ background:rgba(6,11,24,.82); border:1px solid var(--border); border-radius:20px; overflow:hidden; display:flex; flex-direction:column; transition:transform .22s cubic-bezier(.22,1,.36,1),border-color .22s,box-shadow .22s; position:relative; }}
  .m-card:hover {{ border-color:rgba(56,189,248,.52); transform:translateY(-3px); box-shadow:0 20px 44px rgba(0,0,0,.62); }}
  .m-card.selected {{ border-color:#38bdf8; box-shadow:0 0 0 2px rgba(56,189,248,.65), 0 18px 40px rgba(14,165,233,.28); }}
  .m-check {{ position:absolute; top:10px; left:10px; z-index:4; width:28px; height:28px; border-radius:999px; border:2px solid rgba(255,255,255,.78); background:rgba(2,6,18,.78); color:#fff; display:flex; align-items:center; justify-content:center; font-size:.82rem; font-weight:900; cursor:pointer; backdrop-filter:blur(8px); transition:all .16s; opacity:.78; }}
  .m-card:hover .m-check, .m-card.selected .m-check, .m-select-mode .m-check {{ opacity:1; }}
  .m-card.selected .m-check {{ background:linear-gradient(135deg,#38bdf8,#0ea5e9); border-color:#bae6fd; color:#020617; transform:scale(1.08); }}
  .m-card .badge {{ left:46px; }}
  .save-card {{ background:rgba(6,11,24,.86); border:1px solid var(--border); border-radius:20px; padding:16px 18px; display:flex; flex-direction:column; gap:10px; transition:border-color .2s; }}
  .save-card:hover {{ border-color:rgba(56,189,248,.48); }}
  .save-chips {{ display:flex; flex-wrap:wrap; gap:6px; }}
  .save-chip {{ padding:3px 8px; border-radius:7px; background:rgba(255,255,255,.06); border:1px solid rgba(148,197,255,.14); font-family:ui-monospace,SFMono-Regular,Menlo,monospace; font-size:.69rem; color:#cbd5e1; max-width:210px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }}
  .m-thumb {{ aspect-ratio:16/9; background:radial-gradient(circle at 50% 45%,#162544,#070d1c); position:relative; cursor:pointer; display:flex; align-items:center; justify-content:center; overflow:hidden; }}
  .m-thumb img {{ width:100%; height:100%; object-fit:cover; transition:transform .35s cubic-bezier(.22,1,.36,1); }}
  .m-card:hover .m-thumb img {{ transform:scale(1.04); }}
  .m-play-orb {{ position:absolute; width:58px; height:58px; border-radius:999px; background:rgba(255,255,255,.92); color:#020617; display:grid; place-items:center; font-size:1.35rem; padding-left:3px; box-shadow:0 12px 32px rgba(0,0,0,.65); transition:transform .2s,background .2s; pointer-events:none; }}
  .m-card:hover .m-play-orb {{ transform:scale(1.1); background:#38bdf8; }}
  .badge {{ position:absolute; top:10px; left:10px; background:rgba(0,0,0,.78); padding:4px 10px; border-radius:999px; font-size:.74rem; font-weight:800; backdrop-filter:blur(8px); }}
  .badge-right {{ position:absolute; top:10px; right:10px; display:flex; gap:6px; }}
  .badge-vault {{ background:rgba(14,165,233,.92); color:#fff; padding:4px 9px; border-radius:999px; font-size:.69rem; font-weight:800; }}
  .badge-local {{ background:rgba(16,185,129,.88); color:#022c22; padding:4px 9px; border-radius:999px; font-size:.69rem; font-weight:800; }}
  .badge-wait {{ background:rgba(251,191,36,.92); color:#451a03; padding:4px 9px; border-radius:999px; font-size:.69rem; font-weight:800; }}
  .m-meta {{ padding:12px 14px; display:flex; align-items:center; justify-content:space-between; gap:10px; }}
  .m-meta .t {{ font-size:.94rem; font-weight:800; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .m-meta small {{ color:var(--muted); font-size:.75rem; display:block; margin-top:2px; }}

  /* Login Box */
  .login-box {{ max-width:410px; margin:11vh auto; padding:28px; }}

  /* Modals & PrimePlayer Web Cinema Shell (Keyboard + Mobile Touch) */
  .modal {{ position:fixed; inset:0; background:rgba(2,5,12,.96); backdrop-filter:blur(22px); display:none; align-items:center; justify-content:center; z-index:99; padding:12px; flex-direction:column; gap:10px; }}
  .modal.open {{ display:flex; }}
  .pp-shell {{ position:relative; width:min(1360px,97vw); height:min(84vh,820px); background:#02050c; border:1px solid rgba(148,197,255,.18); border-radius:24px; overflow:hidden; display:flex; align-items:center; justify-content:center; box-shadow:0 30px 80px rgba(0,0,0,.88); user-select:none; -webkit-user-select:none; }}
  @media (max-width:700px) {{ .pp-shell {{ width:100vw; height:86vh; border-radius:16px; }} }}
  .pp-shell.hud-hidden .pp-top, .pp-shell.hud-hidden .pp-bottom, .pp-shell.hud-hidden .nav-arrow {{ opacity:0; pointer-events:none; }}
  .pp-shell.hud-hidden {{ cursor:none; }}
  .pp-top {{ position:absolute; top:0; left:0; right:0; z-index:6; padding:14px 18px; background:linear-gradient(180deg,rgba(2,6,18,.88),transparent); display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; transition:opacity .25s; }}
  .pp-stage {{ width:100%; height:100%; display:flex; align-items:center; justify-content:center; position:relative; }}
  .pp-stage img {{ max-width:100%; max-height:100%; object-fit:contain; transition:transform .24s cubic-bezier(.22,1,.36,1); cursor:zoom-in; }}
  .pp-stage img.zoomed {{ transform:scale(2.1); cursor:zoom-out; }}
  .pp-stage video {{ width:100%; height:100%; object-fit:contain; background:#000; display:block; }}
  .pp-bottom {{ position:absolute; left:0; right:0; bottom:0; z-index:6; padding:16px 18px 14px; background:linear-gradient(0deg,rgba(2,6,18,.94) 15%,rgba(2,6,18,.68) 70%,transparent); display:flex; flex-direction:column; gap:10px; transition:opacity .25s; }}
  .pp-track {{ position:relative; height:18px; display:flex; align-items:center; cursor:pointer; touch-action:none; }}
  .pp-rail {{ position:relative; width:100%; height:6px; border-radius:999px; background:rgba(255,255,255,.18); overflow:hidden; transition:height .15s; }}
  .pp-track:hover .pp-rail {{ height:9px; }}
  .pp-buf {{ position:absolute; left:0; top:0; bottom:0; width:0%; background:rgba(255,255,255,.28); border-radius:999px; }}
  .pp-prog {{ position:absolute; left:0; top:0; bottom:0; width:0%; background:linear-gradient(90deg,#38bdf8,#34d399); border-radius:999px; box-shadow:0 0 12px rgba(56,189,248,.65); }}
  .pp-hover-time {{ position:absolute; bottom:24px; transform:translateX(-50%); background:rgba(4,9,22,.94); border:1px solid rgba(56,189,248,.45); padding:3px 8px; border-radius:8px; font-size:.72rem; font-weight:800; font-variant-numeric:tabular-nums; color:#fff; pointer-events:none; display:none; }}
  .pp-seek-flash {{ position:absolute; top:50%; transform:translateY(-50%); z-index:7; padding:12px 18px; border-radius:999px; background:rgba(4,10,24,.82); border:1px solid rgba(56,189,248,.5); color:#fff; font-weight:900; font-size:1.05rem; pointer-events:none; opacity:0; transition:opacity .22s; }}
  .pp-seek-flash.left {{ left:14%; }}
  .pp-seek-flash.right {{ right:14%; }}
  .pp-seek-flash.show {{ opacity:1; }}
  .pp-brand-tag {{ padding:3px 9px; border-radius:999px; background:rgba(56,189,248,.18); border:1px solid rgba(56,189,248,.42); color:#7dd3fc; font-size:.66rem; font-weight:900; letter-spacing:.08em; text-transform:uppercase; }}
  .pp-kbd-hint {{ font-size:.69rem; color:var(--muted); display:flex; gap:10px; flex-wrap:wrap; }}
  @media (max-width:700px) {{ .pp-kbd-hint {{ display:none; }} }}
  .nav-arrow {{ position:absolute; top:50%; transform:translateY(-50%); width:46px; height:46px; border-radius:999px; border:1px solid rgba(255,255,255,.24); background:rgba(8,14,28,.76); color:#fff; font-size:1.4rem; cursor:pointer; display:flex; align-items:center; justify-content:center; z-index:6; transition:opacity .22s,background .16s,color .16s; backdrop-filter:blur(8px); }}
  .nav-arrow:hover {{ background:#fff; color:#020617; }}
  .nav-arrow.prev {{ left:14px; }}
  .nav-arrow.next {{ right:14px; }}
  .confirm-card {{ width:min(440px,94vw); background:rgba(12,20,40,.98); border:1px solid rgba(148,197,255,.22); border-radius:24px; padding:24px; display:flex; flex-direction:column; gap:14px; box-shadow:0 28px 70px rgba(0,0,0,.88); }}
  .game-modal-card {{ width:min(780px,96vw); max-height:88vh; overflow-y:auto; background:rgba(10,16,32,.97); border:1px solid rgba(148,197,255,.2); border-radius:24px; box-shadow:0 28px 70px rgba(0,0,0,.88); }}
  .gm-hero {{ position:relative; height:215px; background:#050814; overflow:hidden; }}
  .gm-hero img {{ width:100%; height:100%; object-fit:cover; opacity:.55; }}
  .gm-hero-ov {{ position:absolute; inset:0; background:linear-gradient(180deg,rgba(10,16,32,.2),rgba(10,16,32,.97)); display:flex; align-items:flex-end; justify-content:space-between; padding:18px 22px; gap:12px; }}
  .gm-body {{ padding:18px 22px 24px; display:flex; flex-direction:column; gap:14px; }}
  .chk-row {{ display:flex; align-items:center; gap:10px; padding:11px 14px; border-radius:14px; background:rgba(255,255,255,.06); border:1px solid rgba(255,255,255,.12); cursor:pointer; font-size:.86rem; font-weight:600; }}
  .chk-row input {{ width:18px; height:18px; accent-color:#fb7185; cursor:pointer; }}
  .toast {{ position:fixed; top:18px; right:18px; z-index:120; background:rgba(11,16,29,.96); border:1px solid rgba(56,189,248,.42); border-left:4px solid var(--emerald); color:#fff; padding:12px 18px; border-radius:15px; font-size:.84rem; font-weight:700; display:none; box-shadow:0 14px 36px rgba(0,0,0,.65); }}
  .toast.show {{ display:block; }}
  .muted {{ color:var(--muted); font-size:.82rem; }}
  .hidden {{ display:none !important; }}
</style>
</head>
<body>
<div class="toast" id="web-toast"></div>

<!-- SLEEK BOOT PRELOADER -->
<div class="boot-preloader" id="boot-preloader">
  <div class="ps-orb-ring">
    <svg viewBox="0 0 80 80" width="32" height="32" fill="none"><path d="M40 6L70 23V57L40 74L10 57V23L40 6Z" stroke="rgba(125,211,252,.7)" stroke-width="3.5"/><path d="M24 62V19H43.5C52.8 19 58.5 24.4 58.5 32.8C58.5 41.2 52.8 46.6 43.5 46.6H24" stroke="#fff" stroke-width="8" stroke-linecap="round" stroke-linejoin="round"/><path d="M41 48L60 62" stroke="#38bdf8" stroke-width="7.5" stroke-linecap="round"/></svg>
  </div>
  <div style="text-align:center;">
    <div style="font-size:1.15rem;font-weight:900;letter-spacing:-.01em;">PrimeStation <span style="color:#38bdf8;">Companion</span></div>
    <div class="muted" id="boot-sub" style="margin-top:4px;">{boot_loading_lbl}</div>
  </div>
  <div class="boot-bar"></div>
</div>

<!-- GLOBAL CONNECTION INTERRUPTED / RECONNECTING OVERLAY -->
<div class="conn-overlay" id="conn-lost-overlay">
  <div class="conn-card">
    <div class="radar-pulse">📡</div>
    <div style="font-size:1.18rem;font-weight:900;">{conn_lost_title}</div>
    <div class="muted" id="conn-lost-desc" style="line-height:1.5;">{conn_lost_desc}</div>
    <div class="boot-bar" style="width:180px;"></div>
    <div class="row" style="justify-content:center;margin-top:4px;">
      <button class="btn sky" id="conn-retry-btn">↻ {conn_retry_lbl}</button>
    </div>
  </div>
</div>

<!-- LOGIN VIEW -->
<div class="wrap {login_cls}" id="login-view">
  <div class="glass login-box">
    <div class="row" style="justify-content:space-between;align-items:center;margin-bottom:14px;">
      <div class="brand">
        <span class="brand-emblem">
          <svg viewBox="0 0 80 80" width="20" height="20" fill="none"><path d="M40 6L70 23V57L40 74L10 57V23L40 6Z" stroke="rgba(125,211,252,.6)" stroke-width="3.5"/><path d="M24 62V19H43.5C52.8 19 58.5 24.4 58.5 32.8C58.5 41.2 52.8 46.6 43.5 46.6H24" stroke="#fff" stroke-width="8" stroke-linecap="round" stroke-linejoin="round"/><path d="M41 48L60 62" stroke="#38bdf8" stroke-width="7.5" stroke-linecap="round"/></svg>
        </span>
        <div>
          <div>PrimeStation</div>
          <div class="muted" style="font-size:.73rem;font-weight:600;">Web Companion Portal</div>
        </div>
      </div>
      <div class="lang-switch" title="Language / Nyelv">
        <button type="button" class="{lang_hu_cls}" onclick="setPortalLang('hu')">HU</button>
        <button type="button" class="{lang_en_cls}" onclick="setPortalLang('en')">EN</button>
      </div>
    </div>
    <p class="muted" style="margin-top:0;line-height:1.5;">{login_sub}</p>
    <form id="login-form" style="display:flex;flex-direction:column;gap:10px;margin-top:14px;">
      <input id="u" type="text" placeholder="{user_ph}" autocomplete="username" value="{default_user}" />
      <input id="p" type="password" placeholder="{pass_ph}" autocomplete="current-password" />
      <button class="btn primary" type="submit" style="justify-content:center;padding:11px 16px;font-size:.88rem;">{login_btn}</button>
      {no_pass_hint}
      <p id="login-err" style="color:#fb7185;font-size:.82rem;margin:0;"></p>
    </form>
  </div>
</div>

<!-- MAIN COMPANION APP -->
<div id="app-view" class="{app_cls}">
  <header class="topbar">
    <div class="topbar-inner">
      <div class="row" style="gap:12px;">
        <div class="brand">
          <span class="brand-emblem">
            <svg viewBox="0 0 80 80" width="19" height="19" fill="none"><path d="M40 6L70 23V57L40 74L10 57V23L40 6Z" stroke="rgba(125,211,252,.6)" stroke-width="3.5"/><path d="M24 62V19H43.5C52.8 19 58.5 24.4 58.5 32.8C58.5 41.2 52.8 46.6 43.5 46.6H24" stroke="#fff" stroke-width="8" stroke-linecap="round" stroke-linejoin="round"/><path d="M41 48L60 62" stroke="#38bdf8" stroke-width="7.5" stroke-linecap="round"/></svg>
          </span>
          <span>PrimeStation</span>
          <span class="dot" id="conn-dot" title="Connection"></span>
        </div>
        <span id="hdr-live-pill" class="live-pill idle">...</span>
      </div>

      <div class="row" style="gap:10px;">
        <nav class="nav-pills">
          <button class="btn active" id="tab-diag">📊 {tab_diag_lbl}</button>
          <button class="btn" id="tab-library">🎮 {tab_lib_lbl}</button>
          {tab_stream}
          <button class="btn" id="tab-appletv">📺 Apple TV</button>
          {tab_torrents}
          {tab_media}
        </nav>
        <div class="lang-switch" title="Language / Nyelv">
          <button type="button" class="{lang_hu_cls}" onclick="setPortalLang('hu')">HU</button>
          <button type="button" class="{lang_en_cls}" onclick="setPortalLang('en')">EN</button>
        </div>
        <button class="btn danger" id="logout-btn" title="{logout_lbl}">🚪 {logout_lbl}</button>
      </div>
    </div>
  </header>

  <main class="wrap">
    <!-- TAB 1: ADVANCED TELEMETRY & COMMAND CENTER -->
    <section id="sec-diag">
      <!-- Row 1: Now Playing + 4 Non-Overlapping Radial Gauges (CPU / GPU / RAM / VRAM) -->
      <div class="hero-row">
        <div id="now-playing-box"></div>
        <div class="glass gauges-card" id="radial-gauges">
          <div class="gauge-item">
            <div class="gauge-ring">
              <svg viewBox="0 0 100 100">
                <circle class="gauge-track" cx="50" cy="50" r="40" />
                <circle class="gauge-arc" id="arc-cpu" cx="50" cy="50" r="40" stroke="#38bdf8" stroke-dasharray="251.33" stroke-dashoffset="251.33" style="filter:drop-shadow(0 0 7px rgba(56,189,248,.65));" />
              </svg>
              <div class="gauge-center"><strong id="g-cpu-pct" style="color:#38bdf8;">0%</strong><small>CPU</small></div>
            </div>
            <div class="gauge-foot" id="g-cpu-foot">— °C • — GHz</div>
          </div>

          <div class="gauge-item">
            <div class="gauge-ring">
              <svg viewBox="0 0 100 100">
                <circle class="gauge-track" cx="50" cy="50" r="40" />
                <circle class="gauge-arc" id="arc-gpu" cx="50" cy="50" r="40" stroke="#34d399" stroke-dasharray="251.33" stroke-dashoffset="251.33" style="filter:drop-shadow(0 0 7px rgba(52,211,153,.65));" />
              </svg>
              <div class="gauge-center"><strong id="g-gpu-pct" style="color:#34d399;">—</strong><small>GPU</small></div>
            </div>
            <div class="gauge-foot" id="g-gpu-foot">— °C • — W</div>
          </div>

          <div class="gauge-item">
            <div class="gauge-ring">
              <svg viewBox="0 0 100 100">
                <circle class="gauge-track" cx="50" cy="50" r="40" />
                <circle class="gauge-arc" id="arc-ram" cx="50" cy="50" r="40" stroke="#a78bfa" stroke-dasharray="251.33" stroke-dashoffset="251.33" style="filter:drop-shadow(0 0 7px rgba(167,139,250,.6));" />
              </svg>
              <div class="gauge-center"><strong id="g-ram-pct" style="color:#a78bfa;">0%</strong><small>RAM</small></div>
            </div>
            <div class="gauge-foot" id="g-ram-foot">— / — GB</div>
          </div>

          <div class="gauge-item">
            <div class="gauge-ring">
              <svg viewBox="0 0 100 100">
                <circle class="gauge-track" cx="50" cy="50" r="40" />
                <circle class="gauge-arc" id="arc-vram" cx="50" cy="50" r="40" stroke="#fbbf24" stroke-dasharray="251.33" stroke-dashoffset="251.33" style="filter:drop-shadow(0 0 7px rgba(251,191,36,.6));" />
              </svg>
              <div class="gauge-center"><strong id="g-vram-pct" style="color:#fbbf24;">—</strong><small>VRAM</small></div>
            </div>
            <div class="gauge-foot" id="g-vram-foot">— / — GB</div>
          </div>
        </div>
      </div>

      <!-- Row 1.5: Always-Visible Exact Hardware Specifications Bar (CPU, GPU/VGA, RAM, System) -->
      <div class="hw-spec-bar" id="hw-spec-bar">
        <div class="hw-spec-item">
          <div class="hw-spec-ico">🧠</div>
          <div class="hw-spec-body">
            <div class="hw-spec-lbl">{hw_cpu_lbl}</div>
            <div class="hw-spec-val" id="hw-cpu-name">—</div>
            <div class="hw-spec-sub" id="hw-cpu-sub">—</div>
          </div>
        </div>
        <div class="hw-spec-item">
          <div class="hw-spec-ico gpu">🎮</div>
          <div class="hw-spec-body">
            <div class="hw-spec-lbl">{hw_gpu_lbl}</div>
            <div class="hw-spec-val" id="hw-gpu-name">—</div>
            <div class="hw-spec-sub" id="hw-gpu-sub">—</div>
          </div>
        </div>
        <div class="hw-spec-item">
          <div class="hw-spec-ico ram">💾</div>
          <div class="hw-spec-body">
            <div class="hw-spec-lbl">{hw_ram_lbl}</div>
            <div class="hw-spec-val" id="hw-ram-name">—</div>
            <div class="hw-spec-sub" id="hw-ram-sub">—</div>
          </div>
        </div>
        <div class="hw-spec-item">
          <div class="hw-spec-ico sys">🖥️</div>
          <div class="hw-spec-body">
            <div class="hw-spec-lbl">{hw_sys_lbl}</div>
            <div class="hw-spec-val" id="hw-sys-name">—</div>
            <div class="hw-spec-sub" id="hw-sys-sub">—</div>
          </div>
        </div>
      </div>

      <!-- Row 2: Real-Time Telemetry Chart Studio -->
      <div class="glass rt-studio">
        <div class="rt-toolbar">
          <div class="row" style="gap:10px;">
            <span class="dot" style="width:8px;height:8px;"></span>
            <strong style="font-size:.96rem;letter-spacing:.01em;">{rt_title}</strong>
            <span class="pill dl" id="rt-rate-badge">60FPS • 1s LIVE</span>
          </div>
          <div class="row" style="gap:8px;">
            <div class="seg" id="rt-win-seg">
              <button class="btn" data-rtwin="30">30s</button>
              <button class="btn active" data-rtwin="60">60s</button>
              <button class="btn" data-rtwin="120">2m</button>
              <button class="btn" data-rtwin="300">5m</button>
            </div>
            <div class="seg">
              <button class="btn active" data-rtmode="all">{f_all}</button>
              <button class="btn" data-rtmode="temps">🔥 °C/W</button>
              <button class="btn" data-rtmode="usage">⚡ %</button>
              <button class="btn" data-rtmode="clocks">🚀 MHz</button>
              <button class="btn" data-rtmode="fps">🎮 FPS</button>
            </div>
            <button class="btn" id="rt-pause-btn" style="padding:6px 11px;font-size:.75rem;">⏸</button>
            <button class="btn" id="rt-clear-btn" style="padding:6px 11px;font-size:.75rem;" title="Reset">↻</button>
          </div>
        </div>

        <div class="rt-grid" id="rt-grid">
          <div class="rt-panel" data-rtpanel="temps">
            <div class="rt-phead">
              <div class="rt-phead-top">
                <div class="rt-ptitle">🔥 {rt_temps}</div>
                <div class="rt-legend" id="leg-temps"></div>
              </div>
              <div class="rt-stats-row" id="stat-temps"></div>
            </div>
            <div class="rt-tip" id="tip-temps"></div>
            <canvas class="rt-canvas" id="cv-temps"></canvas>
          </div>

          <div class="rt-panel" data-rtpanel="usage">
            <div class="rt-phead">
              <div class="rt-phead-top">
                <div class="rt-ptitle">⚡ {rt_usage}</div>
                <div class="rt-legend" id="leg-usage"></div>
              </div>
              <div class="rt-stats-row" id="stat-usage"></div>
            </div>
            <div class="rt-tip" id="tip-usage"></div>
            <canvas class="rt-canvas" id="cv-usage"></canvas>
          </div>

          <div class="rt-panel" data-rtpanel="clocks">
            <div class="rt-phead">
              <div class="rt-phead-top">
                <div class="rt-ptitle">🚀 {rt_clocks}</div>
                <div class="rt-legend" id="leg-clocks"></div>
              </div>
              <div class="rt-stats-row" id="stat-clocks"></div>
            </div>
            <div class="rt-tip" id="tip-clocks"></div>
            <canvas class="rt-canvas" id="cv-clocks"></canvas>
          </div>

          <div class="rt-panel" data-rtpanel="fps">
            <div class="rt-phead">
              <div class="rt-phead-top">
                <div class="rt-ptitle">🎮 {rt_fps}</div>
                <div class="rt-legend" id="leg-fps"></div>
              </div>
              <div class="rt-stats-row" id="stat-fps"></div>
            </div>
            <div class="rt-tip" id="tip-fps"></div>
            <canvas class="rt-canvas" id="cv-fps"></canvas>
          </div>
        </div>

        <!-- Live Per-Core CPU Equalizer Matrix -->
        <div id="core-matrix-wrap" style="margin-top:14px;padding-top:14px;border-top:1px solid rgba(148,197,255,.1);" class="hidden">
          <div class="sec-label" style="margin-bottom:8px;">
            <h2>⚙ {core_title}</h2>
            <span class="muted" id="core-summary" style="font-size:.74rem;font-variant-numeric:tabular-nums;"></span>
          </div>
          <div class="core-grid" id="core-grid"></div>
        </div>
      </div>

      <!-- Row 3: Sensors & Fans | Top Processes | Drives, Controllers & Save Vault -->
      <div class="grid-3" id="hw-details-row"></div>

      <!-- Row 4: Remote Control Deck | Live Remote Security & Activity Timeline -->
      <div class="grid-2" id="diag-extra"></div>
    </section>

    <!-- TAB 2: GAME LIBRARY -->
    <section id="sec-library" class="hidden">
      <div class="row" style="margin-bottom:14px;">
        <input id="lib-search" type="text" placeholder="{lib_search_ph}" style="flex:1;min-width:200px;" />
        <select id="lib-sort" style="width:auto;min-width:170px;">
          <option value="recent">{sort_recent}</option>
          <option value="title">{sort_title}</option>
          <option value="playtime">{sort_play}</option>
          <option value="fps">{sort_fps}</option>
        </select>
        <button class="btn" id="lib-fav-btn">★ {fav_lbl}</button>
        <button class="btn" id="refresh-lib-btn">↻ {refresh_lbl}</button>
      </div>
      <div class="lib-grid" id="lib-grid"></div>
    </section>

    <!-- TAB 3: PRIMETORRENT -->
    <section id="sec-torrents" class="hidden">
      <div id="t-policy-banner"></div>
      <div class="stats" id="t-stats"></div>
      <div class="glass" style="margin-bottom:16px;">
        <div style="font-weight:800;margin-bottom:10px;">{add_title}</div>
        <div class="row" style="margin-bottom:12px;">
          <input id="magnet-in" type="text" placeholder="magnet:?xt=urn:btih:..." style="flex:1;min-width:220px;" />
          <button class="btn sky" id="add-magnet-btn">{add_magnet_lbl}</button>
        </div>
        <div class="dropzone" id="torrent-dropzone">
          <input id="file-in" type="file" accept=".torrent" style="color:var(--muted);font-size:.84rem;max-width:100%;" />
          <button class="btn" id="add-file-btn">{add_file_lbl}</button>
        </div>
      </div>
      <div id="t-list"></div>
    </section>

    <!-- TAB 4: MEDIA GALLERY (LOCAL + SAVE VAULT + SAVES & BACKUPS) -->
    <section id="sec-media" class="hidden">
      <div class="row" style="margin-bottom:14px;">
        <button class="btn active" data-mf="all">{f_all}</button>
        <button class="btn" data-mf="screenshot">{f_shot}</button>
        <button class="btn" data-mf="video">{f_vid}</button>
        <button class="btn" data-mf="local">💾 {f_local}</button>
        <button class="btn" data-mf="vault">☁ Vault</button>
        <button class="btn" data-mf="saves">🎮 {f_saves}</button>
        <button class="btn" data-mf="backups">🗄 {f_backups}</button>
        <select id="game-filter" style="width:auto;min-width:170px;padding:8px 12px;border-radius:999px;">
          <option value="all">{all_games_lbl}</option>
        </select>
        <div class="row" id="media-sel-bar" style="gap:6px;">
          <button class="btn" id="media-sel-toggle">☑ {sel_mode_lbl}</button>
          <button class="btn hidden" id="media-sel-all">{sel_all_lbl}</button>
          <button class="btn hidden" id="media-sel-clear">{cancel_lbl}</button>
          <button class="btn danger hidden" id="media-del-selected">🗑 {del_lbl} (0)</button>
        </div>
        <div class="seg" id="media-size-seg" style="margin-left:auto;">
          <button class="btn" data-msize="m">M</button>
          <button class="btn active" data-msize="l">L</button>
          <button class="btn" data-msize="xl">XL</button>
        </div>
        <button class="btn" id="refresh-media-btn">↻ {refresh_lbl}</button>
      </div>
      <div class="grid" id="m-grid"></div>
    </section>

    <!-- TAB 5: LIVE SCREEN STREAM & REMOTE GAMEPAD PLAY -->
    <section id="sec-stream" class="hidden">
      <div class="glass" style="margin-bottom:16px;">
        <div class="row" style="justify-content:space-between;margin-bottom:12px;">
          <div class="row" style="gap:10px;">
            <span class="dot" id="ls-dot"></span>
            <strong style="font-size:1rem;">📡 {tab_stream_lbl}</strong>
            <span class="pill dl" id="ls-status-pill">{ls_ready_lbl}</span>
            <span class="pill" id="ls-lat-pill" style="display:none;">⚡ --ms</span>
            <span class="pill pause" id="ls-fps-warn-pill" style="display:none;">⚠️ -- FPS</span>
            <span class="pill" id="ls-gp-pill">🎮 {ls_gp_wait_lbl}</span>
          </div>
          <div class="row" style="gap:8px;">
            <button class="btn sky" id="ls-start-btn">▶ {ls_start_lbl}</button>
            <button class="btn danger hidden" id="ls-stop-btn">⏹ {ls_stop_lbl}</button>
            <button class="btn active" id="ls-audio-btn" title="Audio">🔊</button>
            <input id="ls-vol" type="range" min="0" max="1" step="0.05" value="1" style="width:76px;accent-color:#38bdf8;" title="Volume" />
            <button class="btn active" id="ls-kbm-btn" title="Keyboard &amp; Mouse">🖱+⌨️ ON</button>
            <button class="btn" id="ls-lock-btn" title="Pointer Lock for 3D FPS games">🎯 FPS</button>
            <button class="btn hidden" id="ls-shot-btn" title="Screenshot (F9 / Alt+S)">📸 Screenshot <span class="kbd-hint">F9</span></button>
            <button class="btn hidden" id="ls-replay-btn" title="Instant Replay (F10 / Alt+R)">🎬 Replay <span class="kbd-hint">F10</span></button>
            <button class="btn" id="ls-fs-btn">⛶ Fullscreen</button>
          </div>
        </div>

        <!-- Discreet Top Low-FPS Performance Notice (strictly above video, never covers gameplay!) -->
        <div class="stream-lowfps-banner" id="ls-lowfps-banner">
          <span class="stream-lowfps-ico">!</span>
          <span id="ls-lowfps-text"></span>
        </div>

        <!-- 100% clean unobstructed video canvas (ZERO overlay text or browser cursor on top of the picture!) -->
        <div class="stream-stage" id="ls-stage" tabindex="0" style="outline:none;">
          <video id="ls-video" autoplay playsinline style="user-select:none;-webkit-user-drag:none;"></video>
          <div id="ls-placeholder" class="muted" style="position:absolute;text-align:center;padding:20px;pointer-events:none;">
            <div style="font-size:2.4rem;margin-bottom:8px;">📡</div>
            <div style="font-weight:800;color:#e2e8f0;margin-bottom:4px;">{ls_ph_title}</div>
            <div style="font-size:.82rem;">{ls_ph_desc}</div>
          </div>
          <!-- Connecting / Self-Healing Reconnecting Overlay (100% hidden while video plays!) -->
          <div class="stream-stage-loader" id="ls-stage-loader">
            <div class="ps-orb-ring" style="width:64px;height:64px;">
              <span style="font-size:1.35rem;" id="ls-loader-icon">📡</span>
            </div>
            <div style="font-size:1.05rem;font-weight:900;color:#fff;" id="ls-loader-title">{ls_conn_title}</div>
            <div class="muted" id="ls-loader-sub" style="max-width:420px;">{ls_conn_sub}</div>
            <div class="boot-bar" style="width:170px;"></div>
          </div>
        </div>

        <!-- Live Stream Mini-Diagnostics Strip + Real-Time Sparkline Chart (strictly BELOW video!) -->
        <div class="stream-diag-strip" id="ls-diag-strip">
          <div class="stream-kpi-row">
            <div class="stream-kpi"><small>{ls_lat_lbl}</small><strong id="lsd-lat" style="color:#34d399;">—</strong></div>
            <div class="stream-kpi"><small>LAN PING</small><strong id="lsd-ping" style="color:#38bdf8;">—</strong></div>
            <div class="stream-kpi"><small>{ls_net_lbl}</small><strong id="lsd-net" style="color:#a78bfa;">—</strong></div>
            <div class="stream-kpi"><small>STREAM FPS</small><strong id="lsd-fps" style="color:#fbbf24;">—</strong></div>
            <div class="stream-kpi"><small>{ls_drop_lbl}</small><strong id="lsd-drop" style="color:#fb7185;">0</strong></div>
            <div class="stream-kpi"><small>{ls_enc_short_lbl}</small><strong id="lsd-enc" style="color:#e2e8f0;font-size:.84rem;">—</strong></div>
            <div class="stream-kpi"><small>{ls_heal_lbl}</small><strong id="lsd-heal" style="color:#22d3ee;">0</strong></div>
          </div>
          <canvas id="ls-diag-cv"></canvas>
          <div class="row" style="justify-content:space-between;font-size:.69rem;color:var(--muted);">
            <div class="row" style="gap:12px;">
              <span><span style="color:#34d399;">●</span> {ls_lat_lbl} (ms)</span>
              <span><span style="color:#38bdf8;">●</span> Ping (ms)</span>
              <span><span style="color:#a78bfa;">●</span> {ls_net_lbl} (Mbit/s)</span>
              <span><span style="color:#fbbf24;">●</span> Stream FPS</span>
            </div>
            <span id="lsd-res-lbl">—</span>
          </div>
        </div>

        <!-- Remote Gamepad Quick Touch Controls (works on phone/tablet + shows live physical pad status!) -->
        <div class="gp-touch-bar" style="margin-top:12px;">
          <div class="row" style="gap:6px;">
            <button class="btn" onclick="tapRemoteBtn('up')">▲</button>
            <button class="btn" onclick="tapRemoteBtn('down')">▼</button>
            <button class="btn" onclick="tapRemoteBtn('left')">◀</button>
            <button class="btn" onclick="tapRemoteBtn('right')">▶</button>
            <button class="btn sky" onclick="tapRemoteBtn('south')">✕ / A</button>
            <button class="btn" onclick="tapRemoteBtn('east')">○ / B</button>
            <button class="btn" onclick="tapRemoteBtn('start')">≡ Options</button>
            <button class="btn" onclick="tapRemoteBtn('home')">⌂ Overlay</button>
          </div>
          <span class="muted" style="font-size:.75rem;" id="ls-gp-hint">{ls_gp_hint}</span>
        </div>
      </div>

      <!-- Live In-Browser Stream Settings Panel -->
      <div class="glass">
        <div class="sec-label">
          <h2>⚙ {ls_cfg_title}</h2>
          <span class="muted" style="font-size:.74rem;">{ls_cfg_sub}</span>
        </div>
        <div class="stream-ctrl-grid">
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_enc_lbl}</div>
            <select id="ls-encoder">
              <option value="auto">Auto (GPU ★)</option>
              <option value="nvenc">GPU — NVENC (NVIDIA)</option>
              <option value="amf">GPU — AMF (AMD)</option>
              <option value="qsv">GPU — QSV (Intel)</option>
              <option value="cpu">CPU (x264 / x265)</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_scaler_lbl}</div>
            <select id="ls-scaler">
              <option value="auto">Auto (GPU VRAM ★)</option>
              <option value="gpu">GPU (D3D11 Hardware)</option>
              <option value="cpu">CPU (Software)</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_codec_lbl}</div>
            <select id="ls-codec">
              <option value="h264">H.264 (AVC)</option>
              <option value="h265">H.265 (HEVC)</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_mode_lbl}</div>
            <select id="ls-mode">
              <option value="transcode">{ls_mode_tr}</option>
              <option value="source">{ls_mode_src}</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_res_lbl}</div>
            <select id="ls-res">
              <option value="720p">720p</option>
              <option value="1080p">1080p</option>
              <option value="1440p">1440p</option>
              <option value="2160p">2160p (4K)</option>
              <option value="source">{ls_mode_src}</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">FPS</div>
            <select id="ls-fps">
              <option value="30">30 FPS</option>
              <option value="60">60 FPS</option>
              <option value="120">120 FPS</option>
            </select>
          </div>
          <div>
            <div class="muted" id="ls-preset-lbl" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_preset_lbl}</div>
            <select id="ls-preset"></select>
          </div>
          <div>
            <div class="muted" id="ls-tune-lbl" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_tune_lbl}</div>
            <select id="ls-tune"></select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_rc_lbl}</div>
            <select id="ls-rc">
              <option value="cbr">CBR ({ls_rec_lbl})</option>
              <option value="vbr">VBR</option>
              <option value="cqp">CQP / CRF</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_kf_lbl}</div>
            <select id="ls-kf">
              <option value="1">1s ★</option>
              <option value="2">2s</option>
            </select>
          </div>
          <div id="ls-threads-wrap" class="hidden">
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_threads_lbl}</div>
            <select id="ls-threads">
              <option value="0">Auto</option>
              <option value="2">2</option>
              <option value="4" selected>4 ★</option>
              <option value="6">6</option>
              <option value="8">8</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_br_title}: <strong id="ls-br-lbl" style="color:#38bdf8;">15 Mbit/s</strong></div>
            <input id="ls-bitrate" type="range" min="2" max="80" step="1" value="15" style="width:100%;accent-color:#38bdf8;" oninput="document.getElementById('ls-br-lbl').textContent=this.value+' Mbit/s'" />
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_audio_br_lbl}</div>
            <select id="ls-audio-br">
              <option value="128">128 kbps AAC</option>
              <option value="192">192 kbps AAC</option>
              <option value="256">256 kbps AAC</option>
              <option value="320">320 kbps AAC</option>
            </select>
          </div>
          <div>
            <label class="chk-row" style="padding:9px 12px;">
              <input type="checkbox" id="ls-audio-en" checked />
              <span style="font-size:.78rem;">🔊 {ls_audio_en_lbl}</span>
            </label>
          </div>
          <div>
            <label class="chk-row" style="padding:9px 12px;">
              <input type="checkbox" id="ls-allow-gp" checked />
              <span style="font-size:.78rem;">🎮 {ls_gp_en_lbl}</span>
            </label>
          </div>
          <div>
            <label class="chk-row" style="padding:9px 12px;">
              <input type="checkbox" id="ls-show-cursor" />
              <span style="font-size:.78rem;">🖱 {ls_cursor_lbl}</span>
            </label>
          </div>
          <div>
            <button class="btn primary" id="ls-apply-btn" style="width:100%;justify-content:center;padding:10px 14px;">✓ {ls_apply_lbl}</button>
          </div>
        </div>
      </div>
    </section>

    <!-- TAB 6: APPLE TV / MOONLIGHT ZERO-LATENCY STREAMING HOST (MANAGED SUNSHINE ENGINE) -->
    <section id="sec-appletv" class="hidden">
      <div class="glass" style="margin-bottom:16px;">
        <div class="row" style="justify-content:space-between;margin-bottom:14px;">
          <div class="row" style="gap:10px;">
            <span class="dot" id="atv-dot" style="background:var(--muted);box-shadow:none;"></span>
            <strong style="font-size:1.05rem;">📺 {atv_title_lbl}</strong>
            <span class="pill" id="atv-status-pill">...</span>
            <span class="pill dl" id="atv-ip-pill" style="display:none;">IP</span>
            <span class="pill" id="atv-vigem-pill" style="display:none;">🎮 ViGEmBus</span>
          </div>
          <div class="row" style="gap:8px;">
            <button class="btn sky hidden" id="atv-install-btn">⬇ {atv_install_lbl}</button>
            <button class="btn primary" id="atv-start-btn">▶ {atv_start_lbl}</button>
            <button class="btn danger hidden" id="atv-stop-btn">⏹ {atv_stop_lbl}</button>
            <button class="btn" id="atv-refresh-btn">↻ {refresh_lbl}</button>
          </div>
        </div>

        <p class="muted" style="margin:0 0 14px;line-height:1.5;">{atv_intro_lbl}</p>
        <div id="atv-err-box" class="stream-lowfps-banner" style="margin-bottom:12px;"></div>

        <!-- 4-Digit Apple TV Moonlight PIN Pairing -->
        <div style="padding:14px;border-radius:16px;background:rgba(56,189,248,.07);border:1px solid rgba(56,189,248,.24);margin-bottom:14px;">
          <div style="font-size:.82rem;font-weight:800;color:#7dd3fc;margin-bottom:8px;">🔗 {atv_pin_title}</div>
          <div class="row" style="gap:8px;">
            <input id="atv-pin-in" type="text" inputmode="numeric" maxlength="4" placeholder="{atv_pin_ph}" style="width:140px;text-align:center;font-size:1.1rem;font-weight:900;letter-spacing:.28em;" />
            <input id="atv-name-in" type="text" value="Apple TV" placeholder="{atv_dev_ph}" style="flex:1;min-width:160px;" />
            <button class="btn sky" id="atv-pair-btn">✓ {atv_pair_btn}</button>
          </div>
          <div class="muted" style="font-size:.74rem;margin-top:7px;">{atv_pin_hint}</div>
        </div>

        <!-- Paired Apple TV Devices -->
        <div>
          <div style="font-size:.76rem;font-weight:800;letter-spacing:.08em;text-transform:uppercase;color:#93c5fd;margin-bottom:8px;">{atv_paired_lbl}</div>
          <div id="atv-clients-list" class="row" style="gap:8px;"></div>
        </div>
      </div>

      <!-- Apple TV / Sunshine Pro Configuration -->
      <div class="glass">
        <div class="sec-label">
          <h2>⚙ {atv_cfg_title}</h2>
          <span class="muted" style="font-size:.74rem;">{atv_cfg_sub}</span>
        </div>
        <div class="stream-ctrl-grid">
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{atv_host_lbl}</div>
            <input id="atv-host-name" type="text" value="PrimeStation" />
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{atv_cap_lbl}</div>
            <select id="atv-capture">
              <option value="auto">Auto (★)</option>
              <option value="ddx">DXGI Desktop Duplication</option>
              <option value="wgc">Windows Graphics Capture (WGC)</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_enc_lbl}</div>
            <select id="atv-encoder" onchange="syncAtvEncoderFields()">
              <option value="auto">Auto (GPU ★)</option>
              <option value="nvenc">GPU — NVENC (NVIDIA)</option>
              <option value="amf">GPU — AMF (AMD)</option>
              <option value="qsv">GPU — QSV (Intel)</option>
              <option value="cpu">CPU (Software)</option>
            </select>
          </div>

          <!-- NVENC specific -->
          <div class="atv-enc-nv">
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">NVENC Preset</div>
            <select id="atv-nv-preset">
              <option value="p1">P1 (★ Zero Latency)</option>
              <option value="p2">P2 (Fast)</option>
              <option value="p3">P3</option>
              <option value="p4">P4 (Balanced)</option>
              <option value="p5">P5</option>
              <option value="p6">P6 (Quality)</option>
              <option value="p7">P7 (Max Quality)</option>
            </select>
          </div>
          <div class="atv-enc-nv">
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">NVENC Two-Pass</div>
            <select id="atv-nv-twopass">
              <option value="disabled">Disabled (Min Latency)</option>
              <option value="quarter_res">Quarter Res (★)</option>
              <option value="full_res">Full Res (Quality)</option>
            </select>
          </div>

          <!-- AMD specific -->
          <div class="atv-enc-amd hidden">
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">AMD Quality</div>
            <select id="atv-amd-q">
              <option value="speed">Speed (★)</option>
              <option value="balanced">Balanced</option>
              <option value="quality">Quality</option>
            </select>
          </div>
          <div class="atv-enc-amd hidden">
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">AMD Rate Control</div>
            <select id="atv-amd-rc">
              <option value="vbr_latency">VBR Latency (★)</option>
              <option value="cbr">CBR</option>
              <option value="vbr_peak">VBR Peak</option>
              <option value="auto">Auto</option>
            </select>
          </div>

          <!-- Intel QSV specific -->
          <div class="atv-enc-qsv hidden">
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">Intel QSV Preset</div>
            <select id="atv-qsv-preset">
              <option value="veryfast">Veryfast (★)</option>
              <option value="faster">Faster</option>
              <option value="fast">Fast</option>
              <option value="medium">Medium</option>
              <option value="slow">Slow</option>
            </select>
          </div>

          <!-- CPU specific -->
          <div class="atv-enc-cpu hidden">
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">CPU Preset</div>
            <select id="atv-sw-preset">
              <option value="ultrafast">Ultrafast</option>
              <option value="superfast">Superfast (★)</option>
              <option value="veryfast">Veryfast</option>
              <option value="faster">Faster</option>
              <option value="fast">Fast</option>
              <option value="medium">Medium</option>
            </select>
          </div>
          <div class="atv-enc-cpu hidden">
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{ls_threads_lbl}</div>
            <input id="atv-threads" type="number" min="1" max="16" value="2" />
          </div>

          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">HEVC / H.265 &amp; HDR</div>
            <select id="atv-hevc">
              <option value="auto">Auto (★)</option>
              <option value="hdr">HEVC + HDR10</option>
              <option value="enabled">HEVC 8-bit</option>
              <option value="disabled">H.264 Only</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">AV1</div>
            <select id="atv-av1">
              <option value="auto">Auto (★)</option>
              <option value="hdr">AV1 + HDR10</option>
              <option value="enabled">AV1 8-bit</option>
              <option value="disabled">Disabled</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{atv_br_lbl}</div>
            <select id="atv-max-br">
              <option value="0">Unlimited (Client ★)</option>
              <option value="30">30 Mbps</option>
              <option value="50">50 Mbps</option>
              <option value="80">80 Mbps</option>
              <option value="100">100 Mbps</option>
              <option value="150">150 Mbps</option>
              <option value="200">200 Mbps</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">QP (18–36): <strong id="atv-qp-lbl" style="color:#38bdf8;">28</strong></div>
            <input id="atv-qp" type="range" min="18" max="36" step="1" value="28" style="width:100%;accent-color:#38bdf8;" oninput="document.getElementById('atv-qp-lbl').textContent=this.value" />
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{atv_gp_lbl}</div>
            <select id="atv-gamepad">
              <option value="x360">Xbox 360 / XInput (★ PrimeStation + Games)</option>
              <option value="ds4">DualShock 4 (DS4)</option>
              <option value="auto">Auto</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">{atv_enc_mode_lbl}</div>
            <select id="atv-lan-enc">
              <option value="0">Disabled (★ Max Speed)</option>
              <option value="1">Opportunistic</option>
              <option value="2">Mandatory</option>
            </select>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">FEC (%): <strong id="atv-fec-lbl" style="color:#38bdf8;">20%</strong></div>
            <input id="atv-fec" type="range" min="5" max="50" step="5" value="20" style="width:100%;accent-color:#38bdf8;" oninput="document.getElementById('atv-fec-lbl').textContent=this.value+'%'" />
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">Sunshine Port / Web UI</div>
            <div class="row" style="gap:6px;">
              <input id="atv-port" type="number" min="1029" max="65514" value="47989" style="width:96px;" />
              <select id="atv-webui" style="flex:1;">
                <option value="pc">PC Only</option>
                <option value="lan">LAN</option>
              </select>
            </div>
          </div>
          <div>
            <div class="muted" style="font-size:.72rem;font-weight:700;margin-bottom:5px;">Ping Timeout (ms)</div>
            <input id="atv-ping-to" type="number" min="3000" max="60000" step="1000" value="10000" />
          </div>
        </div>

        <div class="row" style="gap:8px;margin-top:12px;">
          <label class="chk-row" style="padding:8px 12px;"><input type="checkbox" id="atv-autostart" /><span style="font-size:.77rem;">🚀 {atv_autostart_lbl}</span></label>
          <label class="chk-row" style="padding:8px 12px;"><input type="checkbox" id="atv-stream-audio" checked /><span style="font-size:.77rem;">🔊 {atv_audio_lbl}</span></label>
          <label class="chk-row" style="padding:8px 12px;"><input type="checkbox" id="atv-ext-audio" /><span style="font-size:.77rem;">🔉 {atv_ext_audio_lbl}</span></label>
          <label class="chk-row" style="padding:8px 12px;"><input type="checkbox" id="atv-dd-match" /><span style="font-size:.77rem;">🖥 {atv_dd_lbl}</span></label>
          <label class="chk-row" style="padding:8px 12px;"><input type="checkbox" id="atv-back-home" checked /><span style="font-size:.77rem;">🎮 {atv_back_home_lbl}</span></label>
          <label class="chk-row atv-enc-nv" style="padding:8px 12px;"><input type="checkbox" id="atv-nv-aq" /><span style="font-size:.77rem;">NVENC Spatial AQ</span></label>
          <label class="chk-row atv-enc-nv" style="padding:8px 12px;"><input type="checkbox" id="atv-nv-hags" checked /><span style="font-size:.77rem;">NVENC HAGS RT</span></label>
          <label class="chk-row" style="padding:8px 12px;"><input type="checkbox" id="atv-upnp" /><span style="font-size:.77rem;">UPnP</span></label>
        </div>

        <div class="row" style="gap:10px;margin-top:14px;">
          <button class="btn primary" id="atv-apply-btn" style="flex:1;justify-content:center;padding:11px 16px;">✓ {ls_apply_lbl} (Sunshine)</button>
          <a id="atv-sunshine-ui-link" class="btn hidden" target="_blank" rel="noopener noreferrer" href="#">🌐 Sunshine Web UI</a>
        </div>
      </div>
    </section>
  </main>
</div>

<!-- Game Detail Modal -->
<div class="modal" id="game-modal">
  <div class="game-modal-card" id="game-modal-content"></div>
</div>

<!-- PrimePlayer Web (Cinema Video Player & 4K Photo Viewer — Keyboard & Mobile Touch Ready) -->
<div class="modal" id="preview-modal">
  <div class="pp-shell" id="pp-shell">
    <div class="pp-top">
      <div class="row" style="gap:10px;min-width:0;flex:1;">
        <span class="pp-brand-tag">PrimePlayer</span>
        <div style="min-width:0;flex:1;">
          <div id="preview-title" style="font-weight:900;font-size:1rem;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;"></div>
          <div id="preview-sub" class="muted" style="font-size:.76rem;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;"></div>
        </div>
      </div>
      <div class="row" style="gap:7px;">
        <button class="btn hidden" id="preview-zoom-btn">🔍 Zoom</button>
        <a id="preview-dl" class="btn sky" download>↓ {dl_lbl}</a>
        <button class="btn danger" id="preview-del-btn">🗑 {del_lbl}</button>
        <button class="btn" id="preview-close">✕ {close_lbl}</button>
      </div>
    </div>

    <div class="pp-seek-flash left" id="pp-flash-l">⏪ -10s</div>
    <div class="pp-seek-flash right" id="pp-flash-r">+10s ⏩</div>
    <button class="nav-arrow prev" id="preview-prev" title="Prev">‹</button>
    <div class="pp-stage" id="preview-body"></div>
    <button class="nav-arrow next" id="preview-next" title="Next">›</button>

    <div class="pp-bottom hidden" id="v-controls">
      <div class="pp-track" id="pp-track">
        <div class="pp-hover-time" id="pp-hover-time">0:00</div>
        <div class="pp-rail">
          <div class="pp-buf" id="pp-buf"></div>
          <div class="pp-prog" id="pp-prog"></div>
        </div>
      </div>
      <div class="row" style="justify-content:space-between;gap:8px;">
        <div class="row" style="gap:7px;">
          <button class="btn primary" id="v-play" style="padding:7px 15px;">▶</button>
          <button class="btn" id="v-back10" style="padding:7px 11px;">-10s</button>
          <button class="btn" id="v-fwd10" style="padding:7px 11px;">+10s</button>
          <span id="v-time" style="font-variant-numeric:tabular-nums;font-weight:800;font-size:.82rem;color:#f1f5f9;">0:00 / 0:00</span>
        </div>
        <div class="row" style="gap:7px;">
          <button class="btn" id="v-mute" style="padding:7px 11px;">🔊</button>
          <input type="range" id="v-vol" min="0" max="1" step="0.05" value="1" style="width:76px;accent-color:#38bdf8;" />
          <button class="btn" id="v-speed" style="padding:7px 11px;">1×</button>
          <button class="btn" id="v-loop" style="padding:7px 11px;" title="Loop">🔁</button>
          <button class="btn" id="v-pip" style="padding:7px 11px;" title="Picture-in-Picture">⧉</button>
          <button class="btn" id="v-fs" style="padding:7px 11px;" title="Fullscreen">⛶</button>
        </div>
      </div>
      <div class="pp-kbd-hint">
        <span>Space/K: Play</span><span>←/→: ±5s</span><span>J/L: ±10s</span><span>↑/↓: Vol</span><span>M: Mute</span><span>F: Fullscreen</span><span>N/P: Next/Prev</span>
      </div>
    </div>
  </div>
</div>

<!-- Dark-Glass Confirmation Modal -->
<div class="modal" id="confirm-modal" style="z-index:110;">
  <div class="confirm-card">
    <div id="confirm-title" style="font-weight:900;font-size:1.06rem;"></div>
    <div id="confirm-desc" class="muted" style="line-height:1.45;"></div>
    <label id="confirm-chk-wrap" class="chk-row hidden">
      <input type="checkbox" id="confirm-chk" checked />
      <span id="confirm-chk-lbl"></span>
    </label>
    <div class="row" style="justify-content:flex-end;margin-top:4px;">
      <button class="btn" id="confirm-cancel">{cancel_lbl}</button>
      <button class="btn danger" id="confirm-ok">{del_lbl}</button>
    </div>
  </div>
</div>

<script>
const IS_HU = {is_hu_js};
const ALLOW_T = {allow_t_js};
const ALLOW_M = {allow_m_js};
const ALLOW_S = {allow_s_js};
let activeTab = "diag";
let libraryItems = [];
let libFavOnly = false;
let mediaItems = [];
let mediaFilter = "all";
let gameFilter = "all";
let activePreviewIdx = -1;
let toastTimer = null;
let pendingConfirm = null;

function esc(s) {{
  return String(s ?? "").replace(/[&<>"']/g, c => ({{"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}})[c]);
}}
async function setPortalLang(nextLang) {{
  const cur = IS_HU ? "hu" : "en";
  if (nextLang === cur) return;
  try {{ sessionStorage.setItem("ps_web_tab", activeTab || "diag"); }} catch {{}}
  try {{
    await fetch("/api/lang", {{
      method: "POST",
      headers: {{ "Content-Type": "application/json" }},
      body: JSON.stringify({{ lang: nextLang }}),
    }});
  }} catch {{}}
  location.reload();
}}
function showToast(msg) {{
  const el = document.getElementById("web-toast");
  if (!el) return;
  el.textContent = msg;
  el.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove("show"), 3400);
}}
function fmtSpeed(b) {{
  if (!b || b <= 0) return "0 B/s";
  const u = ["B/s","KB/s","MB/s","GB/s"];
  let i = 0, v = b;
  while (v >= 1024 && i < u.length - 1) {{ v /= 1024; i++; }}
  return v.toFixed(i > 1 ? 1 : 0) + " " + u[i];
}}
function fmtSize(b) {{
  if (!b) return "";
  const u = ["B","KB","MB","GB","TB"];
  let i = 0, v = b;
  while (v >= 1024 && i < u.length - 1) {{ v /= 1024; i++; }}
  return v.toFixed(i > 1 ? 1 : 0) + " " + u[i];
}}
function fmtTime(sec) {{
  if (!isFinite(sec) || sec < 0) return "0:00";
  const m = Math.floor(sec / 60), s = Math.floor(sec % 60);
  return m + ":" + (s < 10 ? "0" : "") + s;
}}
function fmtHours(mins) {{
  if (!mins || mins <= 0) return IS_HU ? "Új" : "Unplayed";
  if (mins < 60) return `${{mins}}${{IS_HU ? "p" : "m"}}`;
  const h = Math.floor(mins / 60), m = mins % 60;
  return m ? `${{h}}${{IS_HU ? "ó" : "h"}} ${{m}}${{IS_HU ? "p" : "m"}}` : `${{h}}${{IS_HU ? "ó" : "h"}}`;
}}
function fmtUptime(secs) {{
  if (!secs) return "0m";
  const h = Math.floor(secs / 3600), m = Math.floor((secs % 3600) / 60);
  return h ? `${{h}}${{IS_HU ? "ó" : "h"}} ${{m}}${{IS_HU ? "p" : "m"}}` : `${{m}}${{IS_HU ? "p" : "m"}}`;
}}
function meterColor(pct) {{
  if (pct >= 86) return "linear-gradient(90deg,#fb7185,#f43f5e)";
  if (pct >= 68) return "linear-gradient(90deg,#fbbf24,#f97316)";
  return "linear-gradient(90deg,#38bdf8,#34d399)";
}}
function tempPillCls(t) {{
  if (t >= 82) return "hot";
  if (t >= 68) return "pause";
  return "seed";
}}

function openConfirm({{ title, desc, showCheck, checkLabel, checkDefault, onConfirm }}) {{
  pendingConfirm = onConfirm;
  document.getElementById("confirm-title").textContent = title;
  document.getElementById("confirm-desc").textContent = desc;
  const wrap = document.getElementById("confirm-chk-wrap");
  const chk = document.getElementById("confirm-chk");
  if (showCheck) {{
    wrap.classList.remove("hidden");
    chk.checked = Boolean(checkDefault);
    document.getElementById("confirm-chk-lbl").textContent = checkLabel;
  }} else wrap.classList.add("hidden");
  document.getElementById("confirm-modal").classList.add("open");
}}
document.getElementById("confirm-cancel")?.addEventListener("click", () => {{
  pendingConfirm = null;
  document.getElementById("confirm-modal").classList.remove("open");
}});
document.getElementById("confirm-ok")?.addEventListener("click", async () => {{
  const fn = pendingConfirm;
  const checked = document.getElementById("confirm-chk").checked;
  pendingConfirm = null;
  document.getElementById("confirm-modal").classList.remove("open");
  if (fn) await fn(checked);
}});

document.getElementById("login-form")?.addEventListener("submit", async (e) => {{
  e.preventDefault();
  const r = await fetch("/api/login", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify({{ username: document.getElementById("u").value, password: document.getElementById("p").value }})
  }});
  if (r.ok) location.reload();
  else document.getElementById("login-err").textContent = IS_HU ? "Hibás felhasználónév vagy jelszó." : "Invalid username or password.";
}});

document.getElementById("logout-btn")?.addEventListener("click", async () => {{
  await fetch("/api/logout", {{ method: "POST" }});
  location.reload();
}});

function switchTab(name) {{
  if (activeTab === "stream" && name !== "stream") stopLiveStream(false);
  activeTab = name;
  ["diag","library","stream","appletv","torrents","media"].forEach(k => {{
    document.getElementById("sec-" + k)?.classList.toggle("hidden", k !== name);
    document.getElementById("tab-" + k)?.classList.toggle("active", k === name);
  }});
  if (name === "diag") loadDiagnostics(true);
  if (name === "library") loadLibrary();
  if (name === "stream") loadStreamConfig();
  if (name === "appletv") loadAppleTvStatus();
  if (name === "torrents") loadTorrents();
  if (name === "media") loadMedia();
}}
document.getElementById("tab-diag")?.addEventListener("click", () => switchTab("diag"));
document.getElementById("tab-library")?.addEventListener("click", () => switchTab("library"));
document.getElementById("tab-stream")?.addEventListener("click", () => switchTab("stream"));
document.getElementById("tab-appletv")?.addEventListener("click", () => switchTab("appletv"));
document.getElementById("tab-torrents")?.addEventListener("click", () => switchTab("torrents"));
document.getElementById("tab-media")?.addEventListener("click", () => switchTab("media"));

let connFailStreak = 0;
let bootHidden = false;
function hideBootPreloader() {{
  if (bootHidden) return;
  bootHidden = true;
  const el = document.getElementById("boot-preloader");
  if (el) el.classList.add("done");
}}
function setConnOnline(ok) {{
  const dot = document.getElementById("conn-dot");
  if (dot) {{
    dot.style.background = ok ? "var(--emerald)" : "var(--amber)";
    dot.style.boxShadow = ok ? "0 0 12px var(--emerald)" : "0 0 12px var(--amber)";
  }}
  const ov = document.getElementById("conn-lost-overlay");
  if (ok) {{
    hideBootPreloader();
    const wasLost = connFailStreak >= 2;
    connFailStreak = 0;
    if (ov) ov.classList.remove("show");
    if (wasLost) showToast(IS_HU ? "Kapcsolat helyreállt!" : "Connection restored!");
  }} else {{
    connFailStreak++;
    if (connFailStreak >= 2 && ov) {{
      ov.classList.add("show");
      const desc = document.getElementById("conn-lost-desc");
      if (desc) {{
        desc.textContent = IS_HU
          ? `A kapcsolat megszakadt a PrimeStation PC-vel. Automatikus újracsatlakozás folyamatban (#${{connFailStreak}})...`
          : `Connection to your PrimeStation PC was interrupted. Reconnecting automatically (#${{connFailStreak}})...`;
      }}
    }}
  }}
}}
document.getElementById("conn-retry-btn")?.addEventListener("click", () => {{
  loadDiagnostics(true);
}});

// === ZERO-JUMP OSCILLOSCOPE STRIP-CHART TELEMETRY ENGINE (60FPS) ===
// Why an already-drawn line can NEVER bend, jump, or shimmer here:
// 1. Immutable per-sample Hermite tangents (`p._m[key]`): computed ONCE as soon as sample `i+1`
//    arrives and frozen forever! Since `playheadT` always trails 3.0s (2-3 samples) behind real-time,
//    100% of the visible curve uses FINAL, IMMUTABLE tangents — new incoming samples NEVER alter
//    a single pixel of any curve segment already drawn on screen!
// 2. Fixed world-time sampling grid: polyline vertices are pinned to absolute timestamps and
//    strictly translate left rigidly pixel-by-pixel like an oscilloscope strip chart!
// 3. Monotonic non-decreasing `playheadT` + non-shrinking Y-axis ceiling (zero vertical jump!).
const RT_CAP = 360;
const RT_LAG_MS = 3000;
const RT_KEYS = ["cpuTemp","gpuTemp","gpuW","cpuPct","gpuPct","ramPct","vramPct","cpuBoostMhz","gpuMhz","gpuMemMhz","fps","low1","low01","frameMs"];
let rtWindow = 60;
const rtBuf = [];
let rtSeeded = false;
let rtPaused = false;
let rtPausedPerfMs = 0;
let rtLastPlayheadT = 0;
let rtHoverFrac = null;
let rtHoverPanel = null;
const rtHighWaterMaxY = {{ temps: 100, usage: 100, clocks: 3000, fps: 120 }};
let cachedSysInfo = null;
let cachedAudioState = null;
let cachedTopProcs = [];
let diagTickCount = 0;
let lastNowPlayingKey = "";
let lastCoreCount = 0;
let lastHwHtml = "";
let lastExtraHtml = "";

// Finalizes immutable Fritsch-Carlson Monotone Hermite tangent for sample `i` using (i-1, i, i+1).
// Once baked on `rtBuf[i]._m[key]`, it NEVER changes again!
function bakeImmutableTangentsAt(idx) {{
  if (idx < 1 || idx >= rtBuf.length - 1) return;
  const pPrev = rtBuf[idx - 1], pCur = rtBuf[idx], pNext = rtBuf[idx + 1];
  if (!pCur._m) pCur._m = {{}};
  for (const key of RT_KEYS) {{
    if (pCur._m[key] !== undefined) continue;
    const y0 = pPrev[key], y1 = pCur[key], y2 = pNext[key];
    if (y0 == null || y1 == null || y2 == null || !isFinite(y0) || !isFinite(y1) || !isFinite(y2)) continue;
    const h0 = Math.max(1, pCur.t - pPrev.t);
    const h1 = Math.max(1, pNext.t - pCur.t);
    const d0 = (y1 - y0) / h0;
    const d1 = (y2 - y1) / h1;
    if (d0 * d1 <= 0) {{
      pCur._m[key] = 0;
    }} else {{
      const w1 = 2 * h1 + h0;
      const w2 = h1 + 2 * h0;
      pCur._m[key] = (w1 + w2) / (w1 / d0 + w2 / d1);
    }}
  }}
}}

function evalBakedHermite(pA, pB, key, x) {{
  const dt = Math.max(1, pB.t - pA.t);
  const s = Math.min(1, Math.max(0, (x - pA.t) / dt));
  const y0 = pA[key], y1 = pB[key];
  const secant = (y1 - y0) / dt;
  const m0 = (pA._m && pA._m[key] !== undefined) ? pA._m[key] : secant;
  const m1 = (pB._m && pB._m[key] !== undefined) ? pB._m[key] : secant;
  const s2 = s * s, s3 = s2 * s;
  return (2 * s3 - 3 * s2 + 1) * y0
    + (s3 - 2 * s2 + s) * dt * m0
    + (-2 * s3 + 3 * s2) * y1
    + (s3 - s2) * dt * m1;
}}

function seedRtHistory(history, vramTotMb) {{
  if (rtSeeded || !Array.isArray(history) || !history.length) return;
  const wallNow = Date.now();
  const perfNow = performance.now();
  const fresh = history.filter(p => {{
    const ts = p.timestampMs || 0;
    return ts > 0 && wallNow - ts <= 5 * 60 * 1000 && ts <= wallNow + 5000;
  }});
  if (!fresh.length) return;
  rtSeeded = true;
  fresh.slice(-RT_CAP).forEach(p => {{
    const ageMs = Math.max(0, wallNow - (p.timestampMs || wallNow));
    const vramPct = vramTotMb && p.gpuVramUsedMb != null ? Math.min(100, (p.gpuVramUsedMb / vramTotMb) * 100) : null;
    rtBuf.push({{
      t: perfNow - ageMs,
      wallT: p.timestampMs || wallNow,
      _m: {{}},
      cpuTemp: p.cpuTempC ?? null,
      gpuTemp: p.gpuTempC ?? null,
      gpuW: p.gpuPowerW ?? null,
      cpuPct: p.cpuUsagePercent ?? null,
      gpuPct: p.gpuUsagePercent ?? null,
      ramPct: p.ramPercent ?? null,
      vramPct,
      cpuBoostMhz: p.cpuClockMhz ?? null,
      cpuAvgMhz: p.cpuClockMhz ?? null,
      gpuMhz: p.gpuClockMhz ?? null,
      gpuMemMhz: p.gpuMemClockMhz ?? null,
      fps: null,
      low1: null,
      low01: null,
      frameMs: null,
    }});
  }});
  rtBuf.sort((a, b) => a.t - b.t);
  for (let i = 1; i < rtBuf.length - 1; i++) bakeImmutableTangentsAt(i);
  updateRtLegends();
}}

function pushRtSample(tel, fps) {{
  if (rtPaused) return;
  const perfNow = performance.now();
  const prevT = rtBuf.length ? rtBuf[rtBuf.length - 1].t : 0;
  const sampleT = Math.max(perfNow, prevT + 50);
  const vramPct = tel.gpuVramTotalMb && tel.gpuVramUsedMb != null
    ? Math.min(100, (tel.gpuVramUsedMb / tel.gpuVramTotalMb) * 100)
    : null;
  rtBuf.push({{
    t: sampleT,
    wallT: Date.now(),
    _m: {{}},
    cpuTemp: tel.cpuTempC ?? null,
    gpuTemp: tel.gpuTempC ?? null,
    gpuW: tel.gpuPowerW ?? null,
    cpuPct: tel.cpuUsagePercent ?? null,
    gpuPct: tel.gpuUsagePercent ?? null,
    ramPct: tel.ramPercent ?? null,
    vramPct,
    cpuBoostMhz: tel.cpuBoostClockMhz ?? tel.cpuClockMhz ?? null,
    cpuAvgMhz: tel.cpuClockMhz ?? null,
    gpuMhz: tel.gpuClockMhz ?? null,
    gpuMemMhz: tel.gpuMemClockMhz ?? null,
    fps: fps?.fps ?? null,
    low1: fps?.low1Fps ?? null,
    low01: fps?.low01Fps ?? null,
    frameMs: fps?.frametimeMs ?? null,
  }});
  if (rtBuf.length >= 3) bakeImmutableTangentsAt(rtBuf.length - 2);
  while (rtBuf.length > RT_CAP) rtBuf.shift();
  updateRtLegends();
}}

function calcSeriesStats(slice, key) {{
  let min = Infinity, max = -Infinity, sum = 0, cnt = 0;
  for (const p of slice) {{
    const v = p[key];
    if (v != null && isFinite(v)) {{
      if (v < min) min = v;
      if (v > max) max = v;
      sum += v;
      cnt++;
    }}
  }}
  return cnt ? {{ min: Math.round(min), avg: Math.round(sum / cnt), max: Math.round(max) }} : null;
}}

function updateRtLegends() {{
  const slice = rtBuf.slice(-rtWindow);
  const last = slice[slice.length - 1];
  if (!last) return;
  const chip = (col, lbl, val) => `<span class="leg-chip"><span style="color:${{col}};">●</span><span>${{lbl}}</span><strong style="color:${{col}};">${{val}}</strong></span>`;
  const statStr = (st, lbl, u) => st ? `<span>${{lbl}} Min <b>${{st.min}}${{u}}</b> · Avg <b>${{st.avg}}${{u}}</b> · Max <b>${{st.max}}${{u}}</b></span>` : "";

  document.getElementById("leg-temps").innerHTML =
    chip("#38bdf8", "CPU", last.cpuTemp != null ? Math.round(last.cpuTemp) + "°C" : "—") +
    chip("#34d399", "GPU", last.gpuTemp != null ? Math.round(last.gpuTemp) + "°C" : "—") +
    (last.gpuW != null ? chip("#fb923c", "PWR", Math.round(last.gpuW) + "W") : "");
  document.getElementById("stat-temps").innerHTML =
    statStr(calcSeriesStats(slice, "cpuTemp"), "CPU", "°") + statStr(calcSeriesStats(slice, "gpuTemp"), "GPU", "°");

  document.getElementById("leg-usage").innerHTML =
    chip("#38bdf8", "CPU", last.cpuPct != null ? Math.round(last.cpuPct) + "%" : "—") +
    chip("#34d399", "GPU", last.gpuPct != null ? Math.round(last.gpuPct) + "%" : "—") +
    chip("#a78bfa", "RAM", last.ramPct != null ? Math.round(last.ramPct) + "%" : "—") +
    chip("#fbbf24", "VRAM", last.vramPct != null ? Math.round(last.vramPct) + "%" : "—");
  document.getElementById("stat-usage").innerHTML =
    statStr(calcSeriesStats(slice, "cpuPct"), "CPU", "%") + statStr(calcSeriesStats(slice, "gpuPct"), "GPU", "%");

  document.getElementById("leg-clocks").innerHTML =
    chip("#60a5fa", "CPU", last.cpuBoostMhz != null ? Math.round(last.cpuBoostMhz) + " MHz" : "—") +
    chip("#f472b6", "GPU", last.gpuMhz != null ? Math.round(last.gpuMhz) + " MHz" : "—") +
    (last.gpuMemMhz != null ? chip("#c084fc", "MEM", Math.round(last.gpuMemMhz) + " MHz") : "");
  document.getElementById("stat-clocks").innerHTML =
    statStr(calcSeriesStats(slice, "cpuBoostMhz"), "CPU", "") + statStr(calcSeriesStats(slice, "gpuMhz"), "GPU", "");

  document.getElementById("leg-fps").innerHTML =
    chip("#34d399", "FPS", last.fps != null ? last.fps : "—") +
    chip("#fbbf24", "1%", last.low1 != null ? last.low1 : "—") +
    chip("#e879f9", "FT", last.frameMs != null ? last.frameMs.toFixed(1) + "ms" : "—");
  document.getElementById("stat-fps").innerHTML = statStr(calcSeriesStats(slice, "fps"), "FPS", "");
}}

function drawGlowChart(canvasId, panelKey, series, opts) {{
  const cv = document.getElementById(canvasId);
  if (!cv || cv.offsetParent === null) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = cv.clientWidth || 400;
  const h = cv.clientHeight || 176;
  if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {{
    cv.width = Math.round(w * dpr);
    cv.height = Math.round(h * dpr);
  }}
  const ctx = cv.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  const padL = 46, padR = 54, padT = 14, padB = 24;
  const plotW = Math.max(30, w - padL - padR);
  const plotH = Math.max(30, h - padT - padB);
  const winMs = rtWindow * 1000;
  const basePerf = rtPaused ? rtPausedPerfMs : performance.now();
  const latestSampleT = rtBuf.length ? rtBuf[rtBuf.length - 1].t : basePerf;
  // Strictly monotonic constant-lag playhead (trails RT_LAG_MS=3s behind real-time so EVERY
  // rendered curve segment is 100% finalized and IMMUTABLE — never bends when new samples arrive!)
  const rawPlayhead = Math.min(latestSampleT, basePerf - RT_LAG_MS);
  if (!rtPaused) {{
    rtLastPlayheadT = rtLastPlayheadT > 0 ? Math.max(rtLastPlayheadT, rawPlayhead) : rawPlayhead;
  }}
  const playheadT = rtPaused ? Math.min(latestSampleT, rtLastPlayheadT || rawPlayhead) : rtLastPlayheadT;
  const startT = playheadT - winMs;
  const visible = rtBuf.filter(p => p.t >= startT - 5000 && p.t <= playheadT + 5000);

  let minY = opts.minY ?? 0;
  let maxY = opts.maxY ?? 100;
  if (opts.autoMax) {{
    // Non-shrinking high-water ceiling: ONLY expands if a value exceeds current ceiling,
    // NEVER shrinks/oscillates as old peaks scroll off -> already-drawn lines stay 100% vertically rock-steady!
    let peak = Math.max(opts.minTop ?? 60, rtHighWaterMaxY[panelKey] || 0);
    for (const s of series) {{
      if (s.secondary) continue;
      for (const p of visible) {{
        const v = p[s.key];
        if (v != null && v * 1.12 > peak) peak = v * 1.12;
      }}
    }}
    const stepped = Math.ceil(peak / (opts.step || 10)) * (opts.step || 10);
    if (stepped > (rtHighWaterMaxY[panelKey] || 0)) rtHighWaterMaxY[panelKey] = stepped;
    maxY = rtHighWaterMaxY[panelKey];
  }}

  // Subtle vertical time-grid & horizontal value-grid
  ctx.font = "600 10px Inter,system-ui,sans-serif";
  ctx.textBaseline = "middle";
  const yTicks = 4;
  for (let i = 0; i <= yTicks; i++) {{
    const f = i / yTicks;
    const y = padT + plotH * (1 - f);
    const val = Math.round(minY + (maxY - minY) * f);
    ctx.strokeStyle = i === 0 ? "rgba(148,197,255,0.16)" : "rgba(148,197,255,0.065)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + plotW, y);
    ctx.stroke();
    ctx.fillStyle = "rgba(148,163,184,0.72)";
    ctx.textAlign = "right";
    ctx.fillText(val + (opts.unit || ""), padL - 7, y);
  }}

  const xTicks = 4;
  ctx.textAlign = "center";
  ctx.fillStyle = "rgba(148,163,184,0.52)";
  for (let i = 0; i <= xTicks; i++) {{
    const f = i / xTicks;
    const x = padL + plotW * f;
    ctx.strokeStyle = "rgba(148,197,255,0.045)";
    ctx.beginPath();
    ctx.moveTo(x, padT);
    ctx.lineTo(x, padT + plotH);
    ctx.stroke();
    const secAgo = Math.round(rtWindow * (1 - f));
    const lbl = secAgo === 0 ? (IS_HU ? "MOST" : "NOW") : `-${{secAgo}}s`;
    ctx.fillText(lbl, x, padT + plotH + 12);
  }}

  // Thermal threshold warning line
  if (opts.warnY != null && opts.warnY > minY && opts.warnY < maxY) {{
    const wy = padT + plotH * (1 - (opts.warnY - minY) / (maxY - minY));
    ctx.save();
    ctx.setLineDash([4, 4]);
    ctx.strokeStyle = "rgba(251,113,133,0.42)";
    ctx.beginPath();
    ctx.moveTo(padL, wy);
    ctx.lineTo(padL + plotW, wy);
    ctx.stroke();
    ctx.fillStyle = "rgba(253,164,175,0.72)";
    ctx.textAlign = "left";
    ctx.fillText(opts.warnY + (opts.unit || ""), padL + 4, wy - 7);
    ctx.restore();
  }}

  if (visible.length < 2 || playheadT <= visible[0].t) {{
    ctx.fillStyle = "rgba(148,163,184,0.6)";
    ctx.textAlign = "center";
    ctx.fillText(IS_HU ? "Élő telemetria pufferelése (3 mp)..." : "Buffering real-time telemetry (3s)...", padL + plotW / 2, padT + plotH / 2);
    return;
  }}

  ctx.save();
  ctx.beginPath();
  ctx.rect(padL, padT - 4, plotW + 4, plotH + 8);
  ctx.clip();

  let anyDrawn = false;
  const edgeBadges = [];
  const pulseR = 5.0 + Math.sin(performance.now() * 0.0045) * 1.6;
  // FIXED world-time grid step so every vertex stays pinned to its exact timestamp and strictly
  // translates left pixel-by-pixel with ZERO sub-pixel wobble!
  const gridStepMs = Math.max(150, Math.round(winMs / 160));

  for (const s of series) {{
    const sMin = s.minY ?? minY;
    const sMax = s.maxY ?? maxY;
    const toY = (v) => {{
      const clamped = Math.min(sMax, Math.max(sMin, v));
      const norm = (clamped - sMin) / (sMax - sMin || 1);
      return padT + plotH * (1 - norm);
    }};

    const valid = visible.filter(p => p[s.key] != null && isFinite(p[s.key]));
    if (valid.length < 2) continue;

    const tFrom = Math.max(startT, valid[0].t);
    const tTo = Math.min(playheadT, valid[valid.length - 1].t);
    if (tTo <= tFrom) continue;

    // Collect fixed world-time ticks + exact start/end boundaries
    const sampleTimes = [tFrom];
    const firstTick = Math.ceil(tFrom / gridStepMs) * gridStepMs;
    for (let tk = firstTick; tk < tTo; tk += gridStepMs) {{
      if (tk > tFrom) sampleTimes.push(tk);
    }}
    sampleTimes.push(tTo);

    const pts = [];
    let segIdx = 0;
    let lastVal = null;
    for (const tk of sampleTimes) {{
      while (segIdx < valid.length - 2 && valid[segIdx + 1].t < tk) segIdx++;
      const interp = Math.min(sMax, Math.max(sMin, evalBakedHermite(valid[segIdx], valid[segIdx + 1], s.key, tk)));
      const x = padL + plotW - ((playheadT - tk) / winMs) * plotW;
      pts.push({{ x, y: toY(interp), raw: interp }});
      lastVal = interp;
    }}
    if (pts.length < 2) continue;
    anyDrawn = true;

    const trace = () => {{
      ctx.beginPath();
      ctx.moveTo(pts[0].x, pts[0].y);
      for (let i = 1; i < pts.length; i++) {{
        ctx.lineTo(pts[i].x, pts[i].y);
      }}
    }};

    if (s.fill) {{
      trace();
      ctx.lineTo(pts[pts.length - 1].x, padT + plotH);
      ctx.lineTo(pts[0].x, padT + plotH);
      ctx.closePath();
      const grad = ctx.createLinearGradient(0, padT, 0, padT + plotH);
      grad.addColorStop(0, s.fill);
      grad.addColorStop(0.75, "rgba(0,0,0,0.03)");
      grad.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = grad;
      ctx.fill();
    }}

    ctx.save();
    if (s.dashed) ctx.setLineDash([5, 3]);
    ctx.shadowColor = s.color;
    ctx.shadowBlur = s.dashed ? 0 : 9;
    trace();
    ctx.strokeStyle = s.color;
    ctx.lineWidth = s.width || 2.3;
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    ctx.stroke();
    ctx.restore();

    const tip = pts[pts.length - 1];
    ctx.beginPath();
    ctx.arc(tip.x, tip.y, pulseR, 0, Math.PI * 2);
    ctx.fillStyle = s.glow || "rgba(56,189,248,0.22)";
    ctx.fill();
    ctx.beginPath();
    ctx.arc(tip.x, tip.y, 3.1, 0, Math.PI * 2);
    ctx.fillStyle = "#fff";
    ctx.fill();
    ctx.strokeStyle = s.color;
    ctx.lineWidth = 1.8;
    ctx.stroke();

    if (!s.secondary && lastVal != null) {{
      edgeBadges.push({{ y: tip.y, color: s.color, txt: s.edgeFmt ? s.edgeFmt(lastVal) : Math.round(lastVal) + (s.unit || opts.unit || "") }});
    }}
  }}

  if (!anyDrawn && opts.emptyMsg) {{
    ctx.fillStyle = "rgba(148,163,184,0.58)";
    ctx.textAlign = "center";
    ctx.fillText(opts.emptyMsg, padL + plotW / 2, padT + plotH / 2);
  }}
  ctx.restore();

  // Right-edge live value tags (two-pass vertical repulsion so pills NEVER collide!)
  edgeBadges.sort((a, b) => a.y - b.y);
  const minGap = 20;
  for (let i = 0; i < edgeBadges.length; i++) {{
    edgeBadges[i].yy = Math.max(padT + 10, Math.min(padT + plotH - 10, edgeBadges[i].y));
    if (i > 0 && edgeBadges[i].yy - edgeBadges[i - 1].yy < minGap) {{
      edgeBadges[i].yy = edgeBadges[i - 1].yy + minGap;
    }}
  }}
  for (let i = edgeBadges.length - 1; i >= 0; i--) {{
    const maxYSlot = padT + plotH - 10 - (edgeBadges.length - 1 - i) * minGap;
    if (edgeBadges[i].yy > maxYSlot) edgeBadges[i].yy = Math.max(padT + 10, maxYSlot);
  }}
  for (const b of edgeBadges) {{
    const yy = b.yy;
    ctx.fillStyle = "rgba(8,14,28,0.94)";
    ctx.strokeStyle = b.color;
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.roundRect?.(padL + plotW + 5, yy - 9, 45, 18, 6);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = b.color;
    ctx.font = "800 10px Inter,system-ui,sans-serif";
    ctx.textAlign = "center";
    ctx.fillText(b.txt, padL + plotW + 27.5, yy + 0.5);
  }}

  // Interactive hover crosshair + glass readout (time-indexed!)
  const tipEl = document.getElementById("tip-" + panelKey);
  if (rtHoverPanel === panelKey && rtHoverFrac != null && visible.length >= 2) {{
    const hx = padL + rtHoverFrac * plotW;
    const targetT = startT + rtHoverFrac * winMs;
    let sample = visible[0], bestDist = Infinity;
    for (const p of visible) {{
      const d = Math.abs(p.t - targetT);
      if (d < bestDist) {{ bestDist = d; sample = p; }}
    }}
    ctx.save();
    ctx.setLineDash([3, 3]);
    ctx.strokeStyle = "rgba(255,255,255,0.38)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(hx, padT);
    ctx.lineTo(hx, padT + plotH);
    ctx.stroke();
    ctx.restore();
    if (tipEl && sample) {{
      const tsLbl = new Date(sample.wallT || Date.now()).toLocaleTimeString();
      const parts = series
        .map(s => sample[s.key] != null ? `<div><span style="color:${{s.color}};">●</span> ${{s.label}}: <strong style="color:${{s.color}};">${{s.fmt ? s.fmt(sample[s.key]) : Math.round(sample[s.key]) + (s.unit || opts.unit || "")}}</strong></div>` : null)
        .filter(Boolean);
      if (parts.length) {{
        tipEl.innerHTML = `<div class="muted" style="font-size:.66rem;margin-bottom:3px;">${{tsLbl}}</div>` + parts.join("");
        tipEl.classList.add("show");
      }} else tipEl.classList.remove("show");
    }}
  }} else if (tipEl) {{
    tipEl.classList.remove("show");
  }}
}}

function rtAnimLoop() {{
  if (activeTab === "diag" && !document.hidden) {{
    drawGlowChart("cv-temps", "temps", [
      {{ key: "cpuTemp", label: "CPU", color: "#38bdf8", fill: "rgba(56,189,248,0.24)", glow: "rgba(56,189,248,0.28)" }},
      {{ key: "gpuTemp", label: "GPU", color: "#34d399", fill: "rgba(52,211,153,0.2)", glow: "rgba(52,211,153,0.28)" }},
      {{ key: "gpuW", label: "GPU W", color: "#fb923c", width: 1.5, dashed: true, secondary: true, minY: 0, maxY: 450, fmt: v => Math.round(v) + "W", glow: "rgba(251,146,60,0.2)" }},
    ], {{ minY: 20, maxY: 100, warnY: 80, unit: "°C" }});

    drawGlowChart("cv-usage", "usage", [
      {{ key: "cpuPct", label: "CPU", color: "#38bdf8", fill: "rgba(56,189,248,0.2)", glow: "rgba(56,189,248,0.25)" }},
      {{ key: "gpuPct", label: "GPU", color: "#34d399", fill: "rgba(52,211,153,0.16)", glow: "rgba(52,211,153,0.25)" }},
      {{ key: "ramPct", label: "RAM", color: "#a78bfa", width: 1.9, glow: "rgba(167,139,250,0.25)" }},
      {{ key: "vramPct", label: "VRAM", color: "#fbbf24", width: 1.9, glow: "rgba(251,191,36,0.25)" }},
    ], {{ minY: 0, maxY: 100, unit: "%" }});

    drawGlowChart("cv-clocks", "clocks", [
      {{ key: "cpuBoostMhz", label: "CPU Boost", color: "#60a5fa", fill: "rgba(96,165,250,0.22)", glow: "rgba(96,165,250,0.28)", edgeFmt: v => (v/1000).toFixed(2) + "G" }},
      {{ key: "gpuMhz", label: "GPU Core", color: "#f472b6", fill: "rgba(244,114,182,0.18)", glow: "rgba(244,114,182,0.28)", edgeFmt: v => Math.round(v) }},
      {{ key: "gpuMemMhz", label: "VRAM MHz", color: "#c084fc", width: 1.4, dashed: true, secondary: true, minY: 0, maxY: 14000, fmt: v => Math.round(v) + " MHz" }},
    ], {{ minY: 0, autoMax: true, minTop: 2500, step: 500, unit: "" }});

    drawGlowChart("cv-fps", "fps", [
      {{ key: "fps", label: "FPS", color: "#34d399", fill: "rgba(52,211,153,0.26)", glow: "rgba(52,211,153,0.32)" }},
      {{ key: "low1", label: "1% Low", color: "#fbbf24", width: 1.9, glow: "rgba(251,191,36,0.28)" }},
      {{ key: "low01", label: "0.1% Low", color: "#fb7185", width: 1.4, glow: "rgba(251,113,133,0.24)" }},
      {{ key: "frameMs", label: "Frametime", color: "#e879f9", width: 1.5, dashed: true, secondary: true, minY: 0, maxY: 50, fmt: v => v.toFixed(1) + "ms" }},
    ], {{ minY: 0, autoMax: true, minTop: 120, step: 30, unit: "", emptyMsg: IS_HU ? "Élő FPS görbe automatikusan elindul, amint játék fut" : "Live FPS curve starts automatically while playing a game" }});
  }}
  requestAnimationFrame(rtAnimLoop);
}}

["temps","usage","clocks","fps"].forEach(k => {{
  const cv = document.getElementById("cv-" + k);
  if (!cv) return;
  const onMove = (clientX) => {{
    const r = cv.getBoundingClientRect();
    const frac = (clientX - r.left - 44) / Math.max(30, r.width - 90);
    rtHoverPanel = k;
    rtHoverFrac = Math.min(1, Math.max(0, frac));
  }};
  cv.addEventListener("mousemove", e => onMove(e.clientX));
  cv.addEventListener("touchmove", e => {{ if (e.touches[0]) onMove(e.touches[0].clientX); }}, {{ passive: true }});
  cv.addEventListener("mouseleave", () => {{ if (rtHoverPanel === k) rtHoverPanel = null; }});
  cv.addEventListener("touchend", () => {{ if (rtHoverPanel === k) rtHoverPanel = null; }});
}});

document.querySelectorAll("[data-rtwin]").forEach(btn => {{
  btn.addEventListener("click", () => {{
    rtWindow = Number(btn.getAttribute("data-rtwin")) || 60;
    document.querySelectorAll("[data-rtwin]").forEach(b => b.classList.toggle("active", b === btn));
    updateRtLegends();
  }});
}});
document.querySelectorAll("[data-rtmode]").forEach(btn => {{
  btn.addEventListener("click", () => {{
    const mode = btn.getAttribute("data-rtmode");
    document.querySelectorAll("[data-rtmode]").forEach(b => b.classList.toggle("active", b === btn));
    const grid = document.getElementById("rt-grid");
    grid?.classList.toggle("single", mode !== "all");
    document.querySelectorAll("[data-rtpanel]").forEach(p => {{
      p.classList.toggle("hidden", mode !== "all" && p.getAttribute("data-rtpanel") !== mode);
    }});
  }});
}});
document.getElementById("rt-pause-btn")?.addEventListener("click", e => {{
  rtPaused = !rtPaused;
  if (rtPaused) rtPausedPerfMs = performance.now();
  e.currentTarget.textContent = rtPaused ? "▶" : "⏸";
  const b = document.getElementById("rt-rate-badge");
  if (b) b.textContent = rtPaused ? (IS_HU ? "SZÜNET" : "PAUSED") : "60FPS • 1s LIVE";
}});
document.getElementById("rt-clear-btn")?.addEventListener("click", () => {{
  rtBuf.length = 0;
  rtLastPlayheadT = 0;
  rtHighWaterMaxY.clocks = 3000;
  rtHighWaterMaxY.fps = 120;
  showToast(IS_HU ? "Grafikon előzmény törölve" : "Chart buffer cleared");
}});

function setRing(id, circ, pct) {{
  const el = document.getElementById(id);
  if (!el) return;
  const clamped = Math.min(100, Math.max(0, pct || 0));
  el.style.strokeDashoffset = (circ * (1 - clamped / 100)).toFixed(2);
}}

// === REMOTE ACTIONS ===
let volDebounce = null;
async function sendAudio(payload, silent = false) {{
  try {{
    const r = await fetch("/api/audio", {{
      method: "POST",
      headers: {{ "Content-Type": "application/json" }},
      body: JSON.stringify(payload)
    }});
    if (r.ok) {{
      const j = await r.json().catch(() => ({{}}));
      if (j.audio) cachedAudioState = j.audio;
      if (!silent) showToast(IS_HU ? "Hangbeállítás alkalmazva" : "Audio updated");
      loadDiagnostics(true);
    }}
  }} catch {{}}
}}
function onVolSlide(val) {{
  const lbl = document.getElementById("rc-vol-lbl");
  if (lbl) lbl.textContent = val + "%";
  clearTimeout(volDebounce);
  volDebounce = setTimeout(() => sendAudio({{ volume: Number(val) }}, true), 180);
}}
async function triggerRemoteCapture(kind) {{
  showToast(kind === "screenshot"
    ? (IS_HU ? "Screenshot készítése..." : "Capturing screenshot...")
    : (IS_HU ? "Instant Replay mentése..." : "Saving Instant Replay..."));
  try {{
    const r = await fetch("/api/capture/" + kind, {{ method: "POST" }});
    if (r.ok) {{
      showToast(kind === "screenshot" ? (IS_HU ? "Screenshot elmentve!" : "Screenshot saved!") : (IS_HU ? "Instant Replay elmentve!" : "Instant Replay saved!"));
      loadDiagnostics(true);
    }} else {{
      const j = await r.json().catch(() => ({{}}));
      showToast(j.error || (IS_HU ? "Rögzítési hiba" : "Capture failed"));
    }}
  }} catch {{}}
}}
function askStopGame(title) {{
  openConfirm({{
    title: IS_HU ? "Futó játék leállítása" : "Stop Running Game",
    desc: IS_HU ? `Biztosan bezárod ezt a játékot a PC-n: ${{title}}?` : `Are you sure you want to close ${{title}} on your PC?`,
    showCheck: false,
    onConfirm: async () => {{
      const r = await fetch("/api/game/stop", {{ method: "POST" }});
      if (r.ok) {{
        showToast(IS_HU ? "Játék leállítva!" : "Game stopped!");
        document.getElementById("game-modal")?.classList.remove("open");
        loadDiagnostics(true);
        if (activeTab === "library") loadLibrary();
      }}
    }}
  }});
}}
async function launchGameRemote(gameId, title) {{
  showToast((IS_HU ? "Indítás PC-n: " : "Launching on PC: ") + title);
  const r = await fetch(`/api/library/${{encodeURIComponent(gameId)}}/launch`, {{ method: "POST" }});
  if (r.ok) {{
    showToast((IS_HU ? "Elindítva: " : "Launched: ") + title);
    document.getElementById("game-modal")?.classList.remove("open");
    loadDiagnostics(true);
    loadLibrary();
  }} else {{
    const j = await r.json().catch(() => ({{}}));
    showToast(j.error || (IS_HU ? "Indítási hiba" : "Launch failed"));
  }}
}}
async function reconnectVaultRemote() {{
  showToast(IS_HU ? "Save Vault kapcsolat ellenőrzése..." : "Checking Save Vault connection...");
  try {{
    const r = await fetch("/api/vault/reconnect", {{ method: "POST" }});
    const j = await r.json().catch(() => ({{}}));
    if (j.ok) {{
      showToast(j.message || (IS_HU ? "Save Vault aktív és csatlakoztatva!" : "Save Vault connected!"));
    }} else {{
      showToast(j.error || (IS_HU ? "Save Vault jelenleg nem elérhető — újrapróbálkozás..." : "Save Vault unreachable — retrying..."));
    }}
    loadDiagnostics(true);
  }} catch {{}}
}}

function askPower(action, label) {{
  openConfirm({{
    title: `PC — ${{label}}`,
    desc: IS_HU ? `Biztosan végrehajtod ezt a távoli energia-parancsot: ${{label}}?` : `Are you sure you want to send remote power command: ${{label}}?`,
    showCheck: false,
    onConfirm: async () => {{
      const r = await fetch("/api/power", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ action }})
      }});
      if (r.ok) showToast((IS_HU ? "Parancs elküldve: " : "Command sent: ") + label);
    }}
  }});
}}

// === LIVE DIAGNOSTICS POLLING ===
async function loadDiagnostics(forceFull = false) {{
  try {{
    const isFast = !forceFull && cachedSysInfo != null && (diagTickCount % 5 !== 0);
    diagTickCount++;
    const r = await fetch(isFast ? "/api/diagnostics?fast=1" : "/api/diagnostics");
    if (r.status === 401) {{ location.reload(); return; }}
    const d = await r.json();
    setConnOnline(true);

    const rg = d.runningGame;
    const fps = d.fps || {{}};
    const tel = d.telemetry || {{}};
    if (d.system) cachedSysInfo = d.system;
    if (d.audio) cachedAudioState = d.audio;
    if (Array.isArray(d.topProcesses)) cachedTopProcs = d.topProcesses;
    const sys = cachedSysInfo || {{}};
    const audio = cachedAudioState || {{}};
    const ctrl = d.controllers || {{}};
    const vault = d.vault || {{}};
    const counts = d.counts || {{}};
    const activity = d.activity || [];

    seedRtHistory(d.history || [], tel.gpuVramTotalMb);
    pushRtSample(tel, fps);

    // Header Live Pill
    const pill = document.getElementById("hdr-live-pill");
    if (pill) {{
      if (rg) {{
        pill.className = "live-pill";
        pill.textContent = `🎮 ${{rg.title}}${{fps.fps ? " • " + fps.fps + " FPS" : ""}}`;
      }} else {{
        pill.className = "live-pill idle";
        pill.textContent = IS_HU ? "● Készenlét (Menü)" : "● Idle (Menu)";
      }}
    }}
    if (activeTab !== "diag") return;

    // 1. Update 4 Crisp Single-Ring Radial Gauges (ZERO overlap!)
    const cpuPct = Math.round(tel.cpuUsagePercent || 0);
    const gpuPct = tel.gpuUsagePercent != null ? Math.round(tel.gpuUsagePercent) : null;
    const ramPct = Math.round(tel.ramPercent || 0);
    const hasVram = Boolean(tel.gpuVramTotalMb && tel.gpuVramUsedMb != null);
    const vramPct = hasVram ? Math.min(100, Math.round((tel.gpuVramUsedMb / tel.gpuVramTotalMb) * 100)) : 0;
    const vramUsedGb = tel.gpuVramUsedMb != null ? (tel.gpuVramUsedMb / 1024).toFixed(1) : "—";
    const vramTotGb = tel.gpuVramTotalMb != null ? (tel.gpuVramTotalMb / 1024).toFixed(1) : "—";
    const ramTotGb = tel.ramTotalGb || sys.totalMemoryGb || 0;
    const ramUsedGb = tel.ramUsedGb != null ? tel.ramUsedGb : (sys.usedMemoryGb || 0);

    setRing("arc-cpu", 251.33, cpuPct);
    setRing("arc-gpu", 251.33, gpuPct ?? 0);
    setRing("arc-ram", 251.33, ramPct);
    setRing("arc-vram", 251.33, hasVram ? vramPct : 0);

    document.getElementById("g-cpu-pct").textContent = cpuPct + "%";
    document.getElementById("g-cpu-foot").textContent = `${{tel.cpuTempC != null ? Math.round(tel.cpuTempC) + "°C" : "—"}} • ${{tel.cpuClockMhz ? (tel.cpuClockMhz / 1000).toFixed(2) + " GHz" : "—"}}`;
    document.getElementById("g-gpu-pct").textContent = gpuPct != null ? gpuPct + "%" : "—";
    document.getElementById("g-gpu-foot").textContent = `${{tel.gpuTempC != null ? Math.round(tel.gpuTempC) + "°C" : "—"}} • ${{tel.gpuPowerW != null ? Math.round(tel.gpuPowerW) + " W" : (tel.gpuClockMhz ? tel.gpuClockMhz + " MHz" : "—")}}`;
    document.getElementById("g-ram-pct").textContent = ramPct + "%";
    document.getElementById("g-ram-foot").textContent = `${{ramUsedGb.toFixed(1)}} / ${{ramTotGb ? ramTotGb.toFixed(1) : "—"}} GB`;
    document.getElementById("g-vram-pct").textContent = hasVram ? vramPct + "%" : "—";
    document.getElementById("g-vram-foot").textContent = hasVram ? `${{vramUsedGb}} / ${{vramTotGb}} GB` : "—";

    // 1.5. Always-Visible Exact Hardware Specifications Bar (CPU, GPU/VGA, RAM, System/Display)
    const setHw = (id, v) => {{ const e = document.getElementById(id); if (e && e.textContent !== v) e.textContent = v; }};
    const coreCount = Math.max((tel.cpuCoreUsages || []).length, (tel.cpuCoreClocksMhz || []).length);
    setHw("hw-cpu-name", sys.cpuBrand || "—");
    setHw("hw-cpu-sub", [
      coreCount ? `${{coreCount}} ${{IS_HU ? "szál" : "threads"}}` : null,
      tel.cpuBoostClockMhz ? `Boost ${{(tel.cpuBoostClockMhz / 1000).toFixed(2)}} GHz` : null,
      tel.cpuTempC != null ? `${{Math.round(tel.cpuTempC)}}°C` : null,
    ].filter(Boolean).join(" • ") || "—");
    setHw("hw-gpu-name", tel.gpuName || "—");
    setHw("hw-gpu-sub", [
      tel.gpuVramTotalMb ? `${{(tel.gpuVramTotalMb / 1024).toFixed(0)}} GB VRAM` : null,
      tel.gpuDriver ? `Driver ${{tel.gpuDriver}}` : null,
      tel.gpuClockMhz ? `${{tel.gpuClockMhz}} MHz` : null,
    ].filter(Boolean).join(" • ") || "—");
    setHw("hw-ram-name", ramTotGb ? `${{ramTotGb.toFixed(1)}} GB RAM` : "—");
    setHw("hw-ram-sub", `${{ramUsedGb.toFixed(1)}} GB ${{IS_HU ? "használatban" : "used"}} (${{ramPct}}%) • ${{Math.max(0, ramTotGb - ramUsedGb).toFixed(1)}} GB ${{IS_HU ? "szabad" : "free"}}`);
    setHw("hw-sys-name", sys.hostname || "PrimeStation PC");
    setHw("hw-sys-sub", [
      sys.displayWidth && sys.displayHeight ? `${{sys.displayWidth}}×${{sys.displayHeight}}` : null,
      sys.osName ? `${{sys.osName}} ${{sys.osVersion || ""}}`.trim() : null,
    ].filter(Boolean).join(" • ") || "—");

    // 2. Hero Now Playing Card (build structure ONLY on game/state change, update numbers IN-PLACE -> ZERO flicker/jump!)
    const nowBox = document.getElementById("now-playing-box");
    const nowKey = rg
      ? `game:${{rg.gameId}}:${{rg.phase}}`
      : `idle:${{sys.hostname || ""}}:${{tel.gpuDriver || ""}}`;
    if (nowKey !== lastNowPlayingKey) {{
      lastNowPlayingKey = nowKey;
      if (rg) {{
        const gIdEnc = encodeURIComponent(rg.gameId);
        const techTags = (rg.detectedTech || []).concat(rg.graphicsApi ? [rg.graphicsApi] : []).slice(0, 6);
        nowBox.innerHTML = `<div class="hero-now">
          ${{rg.hasHero ? `<img class="hero-bg" src="/api/games/${{gIdEnc}}/art?kind=hero" onerror="this.style.display='none'" />` : ""}}
          <div class="hero-now-inner">
            <div class="row" style="gap:15px;align-items:center;">
              ${{rg.hasCover ? `<img class="hero-cover" src="/api/games/${{gIdEnc}}/art?kind=cover" onerror="this.style.display='none'" />` : ""}}
              <div style="flex:1;min-width:190px;">
                <div class="row" style="gap:7px;margin-bottom:5px;">
                  <span class="tag run">${{rg.phase === "launching" ? (IS_HU ? "INDÍTÁS..." : "LAUNCHING...") : (IS_HU ? "ÉPPEN FUT" : "NOW PLAYING")}}</span>
                  ${{rg.source ? `<span class="tag">${{esc(String(rg.source).toUpperCase())}}</span>` : ""}}
                  <span class="muted" id="np-elapsed" style="font-size:.75rem;font-variant-numeric:tabular-nums;">⏱ 0m</span>
                  <button class="btn danger" style="margin-left:auto;padding:4px 11px;font-size:.73rem;" onclick='askStopGame(${{JSON.stringify(rg.title)}})'>⏹ ${{IS_HU ? "Leállítás" : "Stop"}}</button>
                </div>
                <div style="font-size:1.42rem;font-weight:900;line-height:1.15;">${{esc(rg.title)}}</div>
                <div class="muted" style="margin-top:3px;font-size:.78rem;">${{esc(rg.developer || "")}} ${{rg.playtimeMinutes ? "• " + fmtHours(rg.playtimeMinutes) : ""}}</div>
                ${{techTags.length ? `<div class="tag-row" style="margin-top:6px;">${{techTags.map(t => `<span class="tag">${{esc(t)}}</span>`).join("")}}</div>` : ""}}
              </div>
            </div>
            <div class="fps-strip">
              <div class="fps-box"><small>LIVE FPS</small><strong id="np-fps" style="color:#34d399;">—</strong></div>
              <div class="fps-box"><small>AVG</small><strong id="np-avg" style="color:#38bdf8;">—</strong></div>
              <div class="fps-box"><small>1% LOW</small><strong id="np-low1" style="color:#fbbf24;">—</strong></div>
              <div class="fps-box"><small>0.1% LOW</small><strong id="np-low01" style="color:#fb7185;">—</strong></div>
              <div class="fps-box"><small>FRAME</small><strong id="np-ft" style="color:#e879f9;">—</strong></div>
            </div>
          </div>
        </div>`;
      }} else {{
        nowBox.innerHTML = `<div class="hero-now">
          <div class="hero-now-inner">
            <div>
              <div class="row" style="gap:8px;margin-bottom:6px;">
                <span class="pill seed">● ${{IS_HU ? "PRIMESTATION AKTÍV" : "PRIMESTATION ONLINE"}}</span>
                ${{tel.gpuDriver ? `<span class="tag">Driver v${{esc(tel.gpuDriver)}}</span>` : ""}}
              </div>
              <div style="font-size:1.42rem;font-weight:900;letter-spacing:-.02em;">${{esc(sys.hostname || "PrimeStation PC")}}</div>
              <div class="muted" style="margin-top:3px;">${{esc(sys.cpuBrand || "—")}} &nbsp;•&nbsp; ${{esc(tel.gpuName || "—")}}</div>
            </div>
            <div class="fps-strip">
              <div class="fps-box"><small>${{IS_HU ? "JÁTÉKOK" : "GAMES"}}</small><strong id="np-games" style="color:#38bdf8;">0</strong></div>
              <div class="fps-box"><small>${{IS_HU ? "MÉDIA" : "MEDIA"}}</small><strong id="np-media" style="color:#a78bfa;">0</strong></div>
              <div class="fps-box"><small>${{IS_HU ? "TRÓFEÁK" : "TROPHIES"}}</small><strong id="np-trophies" style="color:#fbbf24;">0</strong></div>
              <div class="fps-box"><small>${{IS_HU ? "ÜZEMIDŐ" : "UPTIME"}}</small><strong id="np-uptime">0m</strong></div>
              <div class="fps-box"><small>${{IS_HU ? "JÁTÉKIDŐ" : "PLAYED"}}</small><strong id="np-played" style="color:#34d399;">0m</strong></div>
            </div>
          </div>
        </div>`;
      }}
    }}
    if (rg) {{
      const elapsedSec = rg.startedAt ? Math.max(0, Math.floor((Date.now() - new Date(rg.startedAt).getTime()) / 1000)) : 0;
      const setTxt = (id, v) => {{ const e = document.getElementById(id); if (e) e.textContent = v; }};
      setTxt("np-elapsed", "⏱ " + fmtUptime(elapsedSec));
      setTxt("np-fps", fps.fps ?? "—");
      setTxt("np-avg", fps.avgFps ?? "—");
      setTxt("np-low1", fps.low1Fps ?? "—");
      setTxt("np-low01", fps.low01Fps ?? "—");
      setTxt("np-ft", fps.frametimeMs ? fps.frametimeMs.toFixed(1) + "ms" : "—");
    }} else {{
      const setTxt = (id, v) => {{ const e = document.getElementById(id); if (e) e.textContent = v; }};
      setTxt("np-games", counts.games || 0);
      setTxt("np-media", counts.media || 0);
      setTxt("np-trophies", counts.trophiesUnlocked || 0);
      setTxt("np-uptime", fmtUptime(tel.uptimeSeconds));
      setTxt("np-played", fmtHours(tel.lifetimePlaytimeMinutes));
    }}

    // 3. Per-Core CPU Equalizer Matrix (build DOM ONCE, animate bars smoothly in-place!)
    const coreUsages = tel.cpuCoreUsages || [];
    const coreClocks = tel.cpuCoreClocksMhz || [];
    const coreWrap = document.getElementById("core-matrix-wrap");
    if (coreWrap && (coreUsages.length > 1 || coreClocks.length > 1)) {{
      coreWrap.classList.remove("hidden");
      const cnt = Math.min(Math.max(coreUsages.length, coreClocks.length), 24);
      document.getElementById("core-summary").textContent =
        `${{Math.max(coreUsages.length, coreClocks.length)}} ${{IS_HU ? "szál" : "threads"}} • Boost ${{tel.cpuBoostClockMhz ? (tel.cpuBoostClockMhz/1000).toFixed(2) + " GHz" : "—"}} • Avg ${{tel.cpuClockMhz ? (tel.cpuClockMhz/1000).toFixed(2) + " GHz" : "—"}}`;
      const cGrid = document.getElementById("core-grid");
      if (cnt !== lastCoreCount) {{
        lastCoreCount = cnt;
        cGrid.innerHTML = Array.from({{ length: cnt }}, (_, i) => `<div class="core-col">
          <div class="core-val" id="cv-${{i}}">0%</div>
          <div class="core-bar-bg"><div class="core-bar-fill" id="cb-${{i}}" style="height:4%;background:linear-gradient(90deg,#38bdf8,#34d399);"></div></div>
          <div class="core-id">C${{i}}</div>
          <div class="core-ghz" id="cg-${{i}}">—</div>
        </div>`).join("");
      }}
      for (let i = 0; i < cnt; i++) {{
        const u = Math.round(coreUsages[i] ?? cpuPct);
        const mhz = coreClocks[i] ?? tel.cpuClockMhz ?? 0;
        const vEl = document.getElementById("cv-" + i);
        const bEl = document.getElementById("cb-" + i);
        const gEl = document.getElementById("cg-" + i);
        if (vEl) vEl.textContent = u + "%";
        if (bEl) {{
          bEl.style.height = Math.max(4, Math.min(100, u)) + "%";
          bEl.style.background = meterColor(u);
        }}
        if (gEl) gEl.textContent = mhz ? (mhz / 1000).toFixed(1) + "G" : "—";
      }}
    }}

    // 4. Hardware Details Row (fixed card min-height, update only when HTML actually changes!)
    const sensors = tel.sensors || [];
    const fans = tel.fans || [];
    const drives = sys.drives || [];
    const pads = ctrl.connectedControllers || [];

    const fanChips = [];
    if (tel.gpuFanRpm != null || tel.gpuFanPercent != null) {{
      fanChips.push(`<div class="sensor-chip"><span>GPU Fan</span><strong style="color:#38bdf8;">${{tel.gpuFanRpm ? tel.gpuFanRpm + " RPM" : tel.gpuFanPercent + "%"}}</strong></div>`);
    }}
    fans.slice(0, 5).forEach(f => {{
      fanChips.push(`<div class="sensor-chip"><span>${{esc(f.label)}}</span><strong style="color:#38bdf8;">${{f.rpm}} RPM</strong></div>`);
    }});

    const sensorChips = sensors.slice(0, 6).map(s => `<div class="sensor-chip">
      <span>${{esc(s.label)}}</span>
      <span class="pill ${{tempPillCls(s.tempC)}}">${{Math.round(s.tempC)}}°C</span>
    </div>`).join("");

    const nextHwHtml = `
      <div class="glass">
        <div class="sec-label"><h2>🌡 ${{IS_HU ? "Szenzorok & Ventilátorok" : "Sensors & Cooling"}}</h2><span class="pill">${{sensors.length + fans.length}}</span></div>
        <div class="sensor-chip-grid" style="margin-bottom:10px;">
          <div class="sensor-chip"><span>CPU Temp</span><span class="pill ${{tel.cpuTempC != null ? tempPillCls(tel.cpuTempC) : ""}}">${{tel.cpuTempC != null ? Math.round(tel.cpuTempC) + "°C" : "—"}}</span></div>
          <div class="sensor-chip"><span>GPU Temp</span><span class="pill ${{tel.gpuTempC != null ? tempPillCls(tel.gpuTempC) : ""}}">${{tel.gpuTempC != null ? Math.round(tel.gpuTempC) + "°C" : "—"}}</span></div>
          ${{sensorChips}}
          ${{fanChips.join("")}}
        </div>
        <div class="kv-row"><span>${{IS_HU ? "GPU Teljesítmény" : "GPU Power"}}</span><strong>${{tel.gpuPowerW != null ? Math.round(tel.gpuPowerW) + " W" : "—"}}</strong></div>
        <div class="kv-row" style="margin-top:4px;"><span>${{IS_HU ? "GPU / VRAM órajel" : "GPU / VRAM Clock"}}</span><strong>${{tel.gpuClockMhz ? tel.gpuClockMhz + " MHz" : "—"}}${{tel.gpuMemClockMhz ? " / " + tel.gpuMemClockMhz + " MHz" : ""}}</strong></div>
      </div>

      <div class="glass">
        <div class="sec-label"><h2>🔥 ${{IS_HU ? "Top Folyamatok" : "Top Processes"}}</h2><span class="pill dl">LIVE</span></div>
        <div style="display:flex;flex-direction:column;gap:7px;">
          ${{cachedTopProcs.length ? cachedTopProcs.slice(0, 6).map(p => `<div class="proc-row">
            <span class="proc-name">${{esc(p.name)}}</span>
            <span class="pill ${{p.cpuPercent >= 25 ? "pause" : "dl"}}">CPU ${{p.cpuPercent.toFixed(1)}}%</span>
            <span class="muted" style="font-size:.73rem;font-variant-numeric:tabular-nums;">${{p.memoryMb >= 1024 ? (p.memoryMb/1024).toFixed(1) + " GB" : p.memoryMb + " MB"}}</span>
          </div>`).join("") : `<div class="muted">${{IS_HU ? "Folyamatlista betöltése..." : "Loading processes..."}}</div>`}}
        </div>
      </div>

      <div class="glass" style="display:flex;flex-direction:column;gap:12px;">
        <div>
          <div class="sec-label" style="margin-bottom:8px;"><h2>🎮 ${{IS_HU ? "Kontrollerek" : "Controllers"}}</h2><span class="pill">${{pads.length}}</span></div>
          ${{pads.length ? pads.map(c => `<div style="padding:8px 11px;border-radius:12px;background:rgba(3,7,18,.5);border:1px solid rgba(255,255,255,.07);display:flex;justify-content:space-between;align-items:center;gap:8px;margin-bottom:6px;">
            <div class="row" style="gap:8px;min-width:0;">
              <span style="width:9px;height:9px;border-radius:999px;background:${{esc(c.lightbarColor || "#38bdf8")}};box-shadow:0 0 8px ${{esc(c.lightbarColor || "#38bdf8")}};"></span>
              <div style="min-width:0;">
                <div style="font-weight:700;font-size:.8rem;display:flex;align-items:center;gap:6px;flex-wrap:wrap;"><span>P${{c.slot}} • ${{esc(c.name)}}</span>${{c.remoteSource === "appletv" ? `<span class="pill" style="background:rgba(255,255,255,.14);border-color:rgba(255,255,255,.32);color:#fff;padding:2px 7px;font-size:.66rem;"> Apple TV</span>` : c.remoteSource === "web" ? `<span class="pill dl" style="padding:2px 7px;font-size:.66rem;">🌐 Web</span>` : ""}}</div>
                <div class="muted" style="font-size:.69rem;">${{c.remoteSource === "appletv" ? "APPLE TV • MOONLIGHT" : c.remoteSource === "web" ? "WEB COMPANION" : esc(c.connectionType.toUpperCase())}}</div>
              </div>
            </div>
            ${{c.remoteSource ? `<span class="pill dl">${{IS_HU ? "Távoli" : "Remote"}}</span>` : `<span class="pill ${{c.charging ? "seed" : "dl"}}">${{c.charging ? "⚡ " : ""}}${{c.batteryPercent != null ? c.batteryPercent + "%" : "—"}}</span>`}}
          </div>`).join("") : `<div class="muted" style="font-size:.78rem;">${{IS_HU ? "Nincs aktív kontroller." : "No controller connected."}}</div>`}}
        </div>

        <div>
          ${{(() => {{
            const vState = !vault.enabled ? "disabled" : (vault.state || (vault.online ? "connected" : "reconnecting"));
            const vPillCls = vState === "connected" ? "seed" : vState === "syncing" ? "dl" : vState === "reconnecting" ? "pause" : vState === "offline" ? "hot" : "";
            const vPillTxt = vState === "disabled"
              ? (IS_HU ? "KIKAPCSOLVA" : "OFF")
              : vState === "connected"
                ? (IS_HU ? "● AKTÍV" : "● ACTIVE")
                : vState === "syncing"
                  ? (IS_HU ? `↻ SZINKRON${{vault.activeTransferPercent ? " " + vault.activeTransferPercent + "%" : ""}}` : `↻ SYNCING${{vault.activeTransferPercent ? " " + vault.activeTransferPercent + "%" : ""}}`)
                  : vState === "reconnecting"
                    ? (IS_HU ? `↻ ÚJRAPRÓBÁLKOZÁS${{vault.retryAttempt ? " #" + vault.retryAttempt : ""}}` : `↻ RETRYING${{vault.retryAttempt ? " #" + vault.retryAttempt : ""}}`)
                    : (IS_HU ? "● MEGSZAKADT" : "● OFFLINE");
            const vSubLine = !vault.enabled
              ? (vault.localVaultDir ? `${{IS_HU ? "Helyi tárhely:" : "Local pool:"}} ${{vault.localVaultDir}}` : (IS_HU ? "Csak helyi adattár aktív" : "Local pool only"))
              : vState === "syncing" && vault.activeTransferLabel
                ? `${{vault.activeTransferDirection === "download" ? "↓" : "↑"}} ${{vault.activeTransferLabel}}`
                : vState === "reconnecting" || vState === "offline"
                  ? `${{IS_HU ? "Kapcsolat megszakadt — helyi tartalék aktív" : "Connection lost — local fallback active"}}${{vault.nextRetrySecs ? ` (${{IS_HU ? "következő próba:" : "next retry:"}} ${{vault.nextRetrySecs}}s)` : ""}}${{vault.lastError ? " • " + vault.lastError : ""}}`
                  : `${{String(vault.backend || "smb").toUpperCase()}}${{vault.target ? " • " + vault.target : ""}}${{vault.pendingMediaCount ? ` • ${{vault.pendingMediaCount}} ${{IS_HU ? "feltöltésre vár" : "pending"}}` : ""}}`;
            return `<div class="sec-label" style="margin-bottom:8px;">
              <h2>💾 ${{IS_HU ? "Meghajtók & Vault" : "Storage & Vault"}}</h2>
              <div class="row" style="gap:6px;">
                <span class="pill ${{vPillCls}}">${{vPillTxt}}</span>
                ${{vault.enabled ? `<button class="btn" style="padding:3px 8px;font-size:.69rem;" onclick="reconnectVaultRemote()" title="${{IS_HU ? "Vault újracsatlakozás" : "Reconnect Vault"}}">↻</button>` : ""}}
              </div>
            </div>
            <div style="padding:8px 10px;border-radius:12px;background:rgba(3,7,18,.52);border:1px solid ${{vState === "connected" ? "rgba(52,211,153,.28)" : vState === "reconnecting" || vState === "offline" ? "rgba(251,191,36,.34)" : "rgba(255,255,255,.07)"}};margin-bottom:9px;font-size:.71rem;color:${{vState === "reconnecting" || vState === "offline" ? "#fde68a" : "#cbd5e1"}};line-height:1.4;word-break:break-word;">
              ${{esc(vSubLine)}}
            </div>`;
          }})()}}
          ${{drives.slice(0, 4).map(dr => {{
            const used = Math.max(0, dr.totalGb - dr.availableGb);
            const pct = dr.totalGb ? Math.round((used / dr.totalGb) * 100) : 0;
            return `<div style="margin-bottom:7px;">
              <div class="kv-row" style="margin-bottom:3px;font-size:.75rem;"><span>${{esc(dr.mountPoint)}} ${{esc(dr.name || "")}}</span><span>${{dr.availableGb.toFixed(0)}} / ${{dr.totalGb.toFixed(0)}} GB</span></div>
              <div class="meter"><div style="width:${{pct}}%;background:${{meterColor(pct)}};"></div></div>
            </div>`;
          }}).join("")}}
        </div>
      </div>
    `;
    if (nextHwHtml !== lastHwHtml) {{
      lastHwHtml = nextHwHtml;
      document.getElementById("hw-details-row").innerHTML = nextHwHtml;
    }}

    // 5. Remote Control Deck + Live Security & Activity Log (only re-render on actual change!)
    const activeEl = document.activeElement;
    const interacting = activeEl && (activeEl.id === "rc-vol" || activeEl.id === "rc-dev");
    const extraEl = document.getElementById("diag-extra");
    if (extraEl && !interacting) {{
      const devs = audio.devices || [];
      const vol = audio.volumePercent != null ? audio.volumePercent : 50;
      const nextExtraHtml = `
        <div class="glass" style="display:flex;flex-direction:column;gap:12px;">
          <div class="sec-label" style="margin-bottom:0;"><h2>🎛 ${{IS_HU ? "Távoli Vezérlőközpont" : "Remote Control Deck"}}</h2><span class="pill dl" id="rc-vol-lbl">${{audio.muted ? (IS_HU ? "Némítva" : "Muted") : vol + "%"}}</span></div>
          <div class="row" style="gap:8px;flex-wrap:nowrap;">
            <button class="btn" style="padding:8px 12px;" onclick="sendAudio({{ muted: ${{!audio.muted}} }})">${{audio.muted ? "🔇" : "🔊"}}</button>
            <input id="rc-vol" type="range" min="0" max="100" value="${{vol}}" oninput="onVolSlide(this.value)" style="flex:1;accent-color:#38bdf8;" />
            <button class="btn ${{audio.micMuted ? "danger" : ""}}" style="padding:8px 12px;" onclick="sendAudio({{ toggleMic: true }})" title="${{IS_HU ? "Mikrofon némítás (DualSense LED)" : "Toggle Mic Mute (DualSense LED)"}}">${{audio.micMuted ? "🎙✕" : "🎙"}}</button>
          </div>
          ${{devs.length ? `<select id="rc-dev" onchange="sendAudio({{ deviceId: this.value }})" style="padding:9px 12px;font-size:.82rem;">
            ${{devs.map(dv => `<option value="${{esc(dv.id)}}" ${{dv.isDefault ? "selected" : ""}}>${{esc(dv.name)}}</option>`).join("")}}
          </select>` : ""}}
          <div class="row" style="gap:8px;">
            <button class="btn sky" style="flex:1;justify-content:center;" onclick="triggerRemoteCapture('screenshot')">📷 Screenshot</button>
            <button class="btn" style="flex:1;justify-content:center;" onclick="triggerRemoteCapture('replay')">🎬 Instant Replay</button>
          </div>
          <div class="row" style="gap:8px;">
            <button class="btn" style="flex:1;justify-content:center;" onclick="askPower('sleep', '${{IS_HU ? "Alvó mód" : "Sleep"}}')">💤 ${{IS_HU ? "Alvás" : "Sleep"}}</button>
            <button class="btn" style="flex:1;justify-content:center;" onclick="askPower('restart', '${{IS_HU ? "Újraindítás" : "Restart"}}')">↻ ${{IS_HU ? "Újraindítás" : "Restart"}}</button>
            <button class="btn danger" style="flex:1;justify-content:center;" onclick="askPower('shutdown', '${{IS_HU ? "Kikapcsolás" : "Shutdown"}}')">⏻ ${{IS_HU ? "Kikapcsolás" : "Shutdown"}}</button>
          </div>
        </div>

        <div class="glass" style="display:flex;flex-direction:column;gap:10px;">
          <div class="sec-label" style="margin-bottom:0;"><h2>🛡 ${{IS_HU ? "Élő Távoli Napló" : "Live Remote Activity Log"}}</h2><span class="pill">${{activity.length}}</span></div>
          <div id="activity-scroll" style="display:flex;flex-direction:column;gap:7px;max-height:210px;overflow-y:auto;padding-right:4px;">
            ${{activity.length ? activity.slice(0, 12).map(a => `<div style="padding:8px 11px;border-radius:12px;background:rgba(3,7,18,.52);border:1px solid rgba(255,255,255,.06);border-left:3px solid ${{a.kind === "warning" ? "#fbbf24" : a.kind === "success" ? "#34d399" : "#38bdf8"}};">
              <div style="display:flex;justify-content:space-between;gap:8px;font-size:.79rem;font-weight:700;">
                <span>${{esc(a.title)}}</span>
                <span class="muted" style="font-size:.69rem;font-variant-numeric:tabular-nums;">${{new Date(a.timestamp).toLocaleTimeString()}}</span>
              </div>
              <div class="muted" style="font-size:.72rem;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${{esc(a.subtitle)}}</div>
            </div>`).join("") : `<div class="muted">${{IS_HU ? "Még nincs naplózott távoli esemény." : "No remote activity recorded yet."}}</div>`}}
          </div>
        </div>
      `;
      if (nextExtraHtml !== lastExtraHtml) {{
        const prevScroll = document.getElementById("activity-scroll")?.scrollTop || 0;
        lastExtraHtml = nextExtraHtml;
        extraEl.innerHTML = nextExtraHtml;
        const sc = document.getElementById("activity-scroll");
        if (sc) sc.scrollTop = prevScroll;
      }}
    }}
  }} catch {{
    setConnOnline(false);
  }}
}}

// === GAME LIBRARY ===
async function loadLibrary() {{
  const grid = document.getElementById("lib-grid");
  if (grid && !libraryItems.length) grid.innerHTML = `<div class="glass muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Könyvtár betöltése..." : "Loading library..."}}</div>`;
  try {{
    const r = await fetch("/api/library");
    if (r.status === 401) {{ location.reload(); return; }}
    libraryItems = await r.json();
    renderLibrary();
  }} catch {{}}
}}
function renderLibrary() {{
  const grid = document.getElementById("lib-grid");
  if (!grid) return;
  const q = (document.getElementById("lib-search")?.value || "").trim().toLowerCase();
  const sort = document.getElementById("lib-sort")?.value || "recent";
  let list = libraryItems.filter(g => {{
    if (libFavOnly && !g.favorite) return false;
    if (q && !(g.title || "").toLowerCase().includes(q) && !(g.developer || "").toLowerCase().includes(q)) return false;
    return true;
  }});
  list.sort((a, b) => {{
    if (a.isRunning !== b.isRunning) return a.isRunning ? -1 : 1;
    if (sort === "title") return (a.sortTitle || a.title).localeCompare(b.sortTitle || b.title);
    if (sort === "playtime") return (b.playtimeMinutes || 0) - (a.playtimeMinutes || 0);
    if (sort === "fps") return (b.latestPerf?.avgFps || 0) - (a.latestPerf?.avgFps || 0);
    return (b.lastPlayed || "").localeCompare(a.lastPlayed || "");
  }});
  window.__filteredLib = list;
  if (!list.length) {{
    grid.innerHTML = `<div class="glass muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Nincs találat a könyvtárban." : "No games match your filter."}}</div>`;
    return;
  }}
  grid.innerHTML = list.map((g, idx) => {{
    const idEnc = encodeURIComponent(g.id);
    const avgFps = g.latestPerf?.avgFps ? Math.round(g.latestPerf.avgFps) : null;
    return `<div class="g-card ${{g.isRunning ? "running" : ""}}" onclick="openGameDetail(${{idx}})">
      <div class="g-art">
        ${{g.hasCover ? `<img src="/api/games/${{idEnc}}/art?kind=cover" loading="lazy" onerror="this.style.display='none'" />` : `<span style="font-size:2rem;opacity:.35;">🎮</span>`}}
        <span class="badge">${{esc(String(g.source || "pc").toUpperCase())}}</span>
        ${{g.isRunning ? `<span class="badge-right"><span class="tag run">${{IS_HU ? "FUT" : "LIVE"}}</span></span>` : g.favorite ? `<span class="badge-right"><span class="tag" style="background:rgba(251,191,36,.85);color:#451a03;">★</span></span>` : ""}}
      </div>
      <div class="g-body">
        <div class="g-title">${{esc(g.title)}}</div>
        <div class="g-meta"><span>${{fmtHours(g.playtimeMinutes)}}</span><span>${{g.installSizeBytes ? fmtSize(g.installSizeBytes) : ""}}</span></div>
        <div class="tag-row">
          ${{avgFps ? `<span class="tag fps">${{avgFps}} FPS</span>` : ""}}
          ${{g.trophies && g.trophies.total ? `<span class="tag">🏆 ${{g.trophies.unlocked}}/${{g.trophies.total}}</span>` : ""}}
          ${{g.mediaCount ? `<span class="tag">📷 ${{g.mediaCount}}</span>` : ""}}
        </div>
      </div>
    </div>`;
  }}).join("");
}}
function openGameDetail(idx) {{
  const g = (window.__filteredLib || [])[idx];
  if (!g) return;
  const idEnc = encodeURIComponent(g.id);
  const perfRows = (g.perfHistory || []).map(p => `<div class="stat" style="padding:10px 12px;">
    <small>${{esc(p.gpuName || "GPU")}} • ${{p.sessions}}× ${{IS_HU ? "mérés" : "runs"}}</small>
    <div class="row" style="gap:14px;margin-top:4px;">
      <span><strong style="color:#34d399;">${{Math.round(p.avgFps)}}</strong> <small style="display:inline;">AVG</small></span>
      <span><strong style="color:#fbbf24;">${{Math.round(p.low1Fps)}}</strong> <small style="display:inline;">1%</small></span>
      <span><strong style="color:#fb7185;">${{Math.round(p.low01Fps)}}</strong> <small style="display:inline;">0.1%</small></span>
    </div>
  </div>`).join("");
  const tech = (g.detectedTech || []).concat(g.graphicsApi ? [g.graphicsApi] : []);
  document.getElementById("game-modal-content").innerHTML = `
    <div class="gm-hero">
      ${{g.hasHero ? `<img src="/api/games/${{idEnc}}/art?kind=hero" onerror="this.style.display='none'" />` : ""}}
      <div class="gm-hero-ov">
        <div>
          <div class="tag-row" style="margin-bottom:6px;">
            <span class="tag">${{esc(String(g.source || "pc").toUpperCase())}}</span>
            ${{g.releaseDate ? `<span class="tag">${{esc(g.releaseDate)}}</span>` : ""}}
            ${{g.installSizeBytes ? `<span class="tag">${{fmtSize(g.installSizeBytes)}}</span>` : ""}}
          </div>
          <div style="font-size:1.5rem;font-weight:900;">${{esc(g.title)}}</div>
          <div class="muted">${{esc(g.developer || "")}}${{g.genres?.length ? " • " + esc(g.genres.slice(0,3).join(", ")) : ""}}</div>
        </div>
        <div class="row" style="gap:8px;">
          ${{g.isRunning
            ? `<button class="btn danger" onclick='askStopGame(${{JSON.stringify(g.title)}})'>⏹ ${{IS_HU ? "Leállítás" : "Stop"}}</button>`
            : `<button class="btn sky" onclick='launchGameRemote(${{JSON.stringify(g.id)}}, ${{JSON.stringify(g.title)}})'>▶ ${{IS_HU ? "Indítás PC-n" : "Launch on PC"}}</button>`}}
          <button class="btn" onclick="document.getElementById('game-modal').classList.remove('open')">✕</button>
        </div>
      </div>
    </div>
    <div class="gm-body">
      <div class="stats" style="margin-bottom:0;">
        <div class="stat"><small>${{IS_HU ? "Játékidő" : "Playtime"}}</small><strong>${{fmtHours(g.playtimeMinutes)}}</strong></div>
        <div class="stat"><small>HowLongToBeat</small><strong>${{g.hltb?.mainHours ? g.hltb.mainHours.toFixed(0) + (IS_HU ? " óra" : " hrs") : "—"}}</strong></div>
        <div class="stat"><small>${{IS_HU ? "Trófeák" : "Trophies"}}</small><strong>${{g.trophies ? g.trophies.unlocked + " / " + g.trophies.total : "—"}}</strong></div>
        <div class="stat"><small>${{IS_HU ? "Mentett média" : "Captures"}}</small><strong>${{g.mediaCount || 0}}</strong></div>
      </div>
      ${{tech.length ? `<div class="tag-row">${{tech.map(t => `<span class="tag">${{esc(t)}}</span>`).join("")}}</div>` : ""}}
      ${{perfRows ? `<div><div class="muted" style="font-weight:700;margin-bottom:8px;">${{IS_HU ? "Mért FPS teljesítmény" : "Recorded FPS Performance"}}</div><div class="stats" style="margin-bottom:0;">${{perfRows}}</div></div>` : ""}}
      ${{g.description ? `<p class="muted" style="margin:0;line-height:1.55;">${{esc(g.description)}}</p>` : ""}}
    </div>
  `;
  document.getElementById("game-modal").classList.add("open");
}}
document.getElementById("game-modal")?.addEventListener("click", e => {{ if (e.target.id === "game-modal") e.target.classList.remove("open"); }});
document.getElementById("lib-search")?.addEventListener("input", renderLibrary);
document.getElementById("lib-sort")?.addEventListener("change", renderLibrary);
document.getElementById("lib-fav-btn")?.addEventListener("click", e => {{ libFavOnly = !libFavOnly; e.currentTarget.classList.toggle("active", libFavOnly); renderLibrary(); }});
document.getElementById("refresh-lib-btn")?.addEventListener("click", loadLibrary);

// === PRIMETORRENT ===
async function loadTorrents() {{
  if (!ALLOW_T) return;
  try {{
    const r = await fetch("/api/torrents");
    if (r.status === 401) {{ location.reload(); return; }}
    const d = await r.json();
    const notice = d.portalNotice || {{}};
    const bannerEl = document.getElementById("t-policy-banner");
    if (bannerEl) {{
      if (notice.suspendedForIso) {{
        bannerEl.innerHTML = `<div class="banner">💿 <span>${{IS_HU ? "ISO lemezkép csatolva — A PrimeTorrent átmenetileg fel van függesztve, amíg a telepítő / ISO aktív." : "ISO image mounted — PrimeTorrent is temporarily suspended while the ISO is mounted."}}</span></div>`;
      }} else if (notice.gameRunning && notice.pauseDuringGameSetting) {{
        bannerEl.innerHTML = `<div class="banner">🎮 <span>${{IS_HU
          ? `Játék fut: <strong>${{esc(notice.runningGameTitle || "")}}</strong> — A torrent letöltés játék közben szüneteltetve van a beállítások alapján (az újonnan hozzáadott torrentek sorba kerülnek, és a játék bezárásakor automatikusan elindulnak).`
          : `Game running: <strong>${{esc(notice.runningGameTitle || "")}}</strong> — Torrent downloads are paused during gameplay per settings (new torrents will queue and resume automatically when the game exits).`}}</span></div>`;
      }} else if (notice.gameRunning) {{
        bannerEl.innerHTML = `<div class="banner info">🎮 <span>${{IS_HU
          ? `Játék fut: <strong>${{esc(notice.runningGameTitle || "")}}</strong> — A torrentezés játék közben is engedélyezve van.`
          : `Game running: <strong>${{esc(notice.runningGameTitle || "")}}</strong> — Torrenting is enabled during gameplay.`}}</span></div>`;
      }} else bannerEl.innerHTML = "";
    }}
    document.getElementById("t-stats").innerHTML = `
      <div class="stat"><small>${{IS_HU ? "Letöltés" : "Download"}}</small><strong style="color:#38bdf8">↓ ${{fmtSpeed(d.downloadSpeed)}}</strong></div>
      <div class="stat"><small>${{IS_HU ? "Feltöltés" : "Upload"}}</small><strong style="color:#34d399">↑ ${{fmtSpeed(d.uploadSpeed)}}</strong></div>
      <div class="stat"><small>${{IS_HU ? "Aktív" : "Active"}}</small><strong>${{d.activeCount || 0}}</strong></div>
      <div class="stat"><small>${{IS_HU ? "Összes" : "Total"}}</small><strong>${{(d.torrents || []).length}}</strong></div>
    `;
    const list = d.torrents || [];
    window.__torrentsList = list;
    const el = document.getElementById("t-list");
    if (!list.length) {{
      el.innerHTML = `<div class="glass muted" style="text-align:center;">${{IS_HU ? "Nincs aktív torrent. Illessz be egy magnet linket vagy tölts fel .torrent fájlt fent!" : "No torrents yet. Paste a magnet link or upload a .torrent file above!"}}</div>`;
      return;
    }}
    el.innerHTML = list.map((t, idx) => {{
      const pct = Math.min(100, Math.round((t.percentDone || 0) * 100));
      const paused = t.status === 0;
      const seeding = t.status === 6 || pct >= 100;
      const badgeCls = paused ? "pause" : seeding ? "seed" : "dl";
      const badgeTxt = paused ? (IS_HU ? "Szünet" : "Paused") : seeding ? (IS_HU ? "Seedelés" : "Seeding") : (IS_HU ? "Letöltés" : "Downloading");
      return `<div class="t-item">
        <div class="row" style="justify-content:space-between;">
          <strong style="word-break:break-word;flex:1;min-width:180px;">${{esc(t.name)}}</strong>
          <div class="row" style="gap:6px;">
            <span class="pill ${{badgeCls}}">${{badgeTxt}}</span>
            <span class="muted">${{pct}}% • ${{fmtSize(t.totalSize)}}</span>
          </div>
        </div>
        <div class="bar"><div style="width:${{pct}}%"></div></div>
        <div class="row" style="justify-content:space-between;">
          <span class="muted">↓ ${{fmtSpeed(t.rateDownload)}} • ↑ ${{fmtSpeed(t.rateUpload)}}</span>
          <div class="row">
            <button class="btn" onclick="ctrlT(${{t.id}}, '${{paused ? "start" : "stop"}}', false)">${{paused ? (IS_HU ? "Indítás" : "Resume") : (IS_HU ? "Szünet" : "Pause")}}</button>
            <button class="btn danger" onclick="askDeleteTorrent(${{idx}})">🗑 ${{IS_HU ? "Törlés" : "Remove"}}</button>
          </div>
        </div>
      </div>`;
    }}).join("");
  }} catch {{}}
}}
function askDeleteTorrent(idx) {{
  const t = (window.__torrentsList || [])[idx];
  if (!t) return;
  openConfirm({{
    title: IS_HU ? "Torrent törlése" : "Remove Torrent",
    desc: t.name,
    showCheck: true,
    checkDefault: true,
    checkLabel: IS_HU ? "Letöltött fájlok törlése is a lemezről (ajánlott)" : "Also delete downloaded files from disk (default)",
    onConfirm: async (delFiles) => {{ await ctrlT(t.id, "remove", delFiles); }}
  }});
}}
async function ctrlT(id, action, del) {{
  const r = await fetch("/api/torrents/control", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify({{ id, action, deleteLocalData: del }})
  }});
  if (r.ok) showToast(action === "remove" ? (IS_HU ? "Torrent törölve" : "Torrent removed") : (IS_HU ? "Művelet végrehajtva" : "Action completed"));
  setTimeout(loadTorrents, 400);
}}
document.getElementById("add-magnet-btn")?.addEventListener("click", async () => {{
  const m = document.getElementById("magnet-in").value.trim();
  if (!m) return;
  showToast(IS_HU ? "Torrent hozzáadása..." : "Adding torrent...");
  const r = await fetch("/api/torrents/magnet", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify({{ magnet: m }})
  }});
  if (r.ok) {{
    const res = await r.json().catch(() => ({{}}));
    document.getElementById("magnet-in").value = "";
    showToast(res.pausedForGame
      ? (IS_HU ? "Torrent sorba állítva (szüneteltetve a játék végéig)!" : "Torrent queued (paused until game exits)!")
      : (IS_HU ? "Magnet torrent hozzáadva!" : "Magnet torrent added!"));
    loadTorrents();
  }} else showToast(IS_HU ? "Hiba történt a hozzáadáskor." : "Failed to add magnet.");
}});
async function uploadTorrentFile(file) {{
  if (!file) return;
  showToast(IS_HU ? ".torrent feltöltése..." : "Uploading .torrent...");
  const buf = await file.arrayBuffer();
  const r = await fetch("/api/torrents/file", {{
    method: "POST",
    headers: {{ "Content-Type": "application/octet-stream", "X-Filename": file.name }},
    body: buf
  }});
  if (r.ok) {{
    const res = await r.json().catch(() => ({{}}));
    const fi = document.getElementById("file-in");
    if (fi) fi.value = "";
    showToast(res.pausedForGame
      ? (IS_HU ? ".torrent sorba állítva (szüneteltetve a játék végéig)!" : ".torrent queued (paused until game exits)!")
      : (IS_HU ? ".torrent hozzáadva a PrimeTorrenthez!" : ".torrent added to PrimeTorrent!"));
    loadTorrents();
  }} else showToast(IS_HU ? "Feltöltési hiba." : "Upload failed.");
}}
document.getElementById("add-file-btn")?.addEventListener("click", () => {{
  const fi = document.getElementById("file-in");
  if (fi && fi.files && fi.files[0]) uploadTorrentFile(fi.files[0]);
}});
const dz = document.getElementById("torrent-dropzone");
dz?.addEventListener("dragover", e => {{ e.preventDefault(); dz.classList.add("drag"); }});
dz?.addEventListener("dragleave", () => dz.classList.remove("drag"));
dz?.addEventListener("drop", e => {{ e.preventDefault(); dz.classList.remove("drag"); if (e.dataTransfer?.files?.[0]) uploadTorrentFile(e.dataTransfer.files[0]); }});

// === MEDIA GALLERY (LOCAL + SAVE VAULT + MULTI-SELECT + SAVES & BACKUPS) ===
let mediaSelectMode = false;
const selectedMediaIds = new Set();
let savesPayload = null;
let savesLoading = false;

function updateMediaSelectBar() {{
  const isSavesOrBackups = mediaFilter === "saves" || mediaFilter === "backups";
  document.getElementById("media-sel-bar")?.classList.toggle("hidden", isSavesOrBackups);
  document.getElementById("media-size-seg")?.classList.toggle("hidden", isSavesOrBackups);
  document.getElementById("game-filter")?.classList.toggle("hidden", mediaFilter === "backups");
  const grid = document.getElementById("m-grid");
  grid?.classList.toggle("m-select-mode", mediaSelectMode || selectedMediaIds.size > 0);

  const tog = document.getElementById("media-sel-toggle");
  const allBtn = document.getElementById("media-sel-all");
  const clrBtn = document.getElementById("media-sel-clear");
  const delBtn = document.getElementById("media-del-selected");
  const cnt = selectedMediaIds.size;

  if (tog) {{
    tog.classList.toggle("active", mediaSelectMode);
    tog.textContent = mediaSelectMode
      ? (IS_HU ? "☑ Kijelölés aktív" : "☑ Selecting")
      : (IS_HU ? "☑ Kijelölés" : "☑ Select");
  }}
  if (allBtn) allBtn.classList.toggle("hidden", !(mediaSelectMode || cnt > 0));
  if (clrBtn) clrBtn.classList.toggle("hidden", cnt === 0);
  if (delBtn) {{
    delBtn.classList.toggle("hidden", cnt === 0);
    delBtn.textContent = IS_HU ? `🗑 Kijelöltek törlése (${{cnt}})` : `🗑 Delete Selected (${{cnt}})`;
  }}
}}

function toggleMediaSelection(id, ev) {{
  if (ev) ev.stopPropagation();
  if (selectedMediaIds.has(id)) selectedMediaIds.delete(id);
  else selectedMediaIds.add(id);
  updateMediaSelectBar();
  const card = document.querySelector(`.m-card[data-mid="${{CSS.escape(id)}}"]`);
  if (card) {{
    const on = selectedMediaIds.has(id);
    card.classList.toggle("selected", on);
    const chk = card.querySelector(".m-check");
    if (chk) chk.textContent = on ? "✓" : "";
  }}
}}

function onMediaCardClick(idx, id) {{
  if (mediaSelectMode || selectedMediaIds.size > 0) {{
    toggleMediaSelection(id);
  }} else {{
    openPreviewIdx(idx);
  }}
}}

async function loadSavesAndBackups() {{
  if (!ALLOW_M) return;
  savesLoading = true;
  try {{
    const r = await fetch("/api/saves");
    if (r.status === 401) {{ location.reload(); return; }}
    if (r.ok) savesPayload = await r.json();
  }} catch {{}}
  savesLoading = false;
  if (mediaFilter === "saves" || mediaFilter === "backups") renderMedia();
}}

async function triggerRemoteConfigBackup() {{
  showToast(IS_HU ? "Rendszer backup készítése..." : "Creating system backup...");
  try {{
    const r = await fetch("/api/saves/backup-config", {{ method: "POST" }});
    if (r.ok) {{
      showToast(IS_HU ? "PrimeStation backup elkészült!" : "PrimeStation backup created!");
      await loadSavesAndBackups();
    }} else {{
      const j = await r.json().catch(() => ({{}}));
      showToast(j.error || (IS_HU ? "Backup hiba" : "Backup failed"));
    }}
  }} catch {{}}
}}

async function loadMedia() {{
  if (!ALLOW_M) return;
  if (mediaFilter === "saves" || mediaFilter === "backups") {{
    await loadSavesAndBackups();
    return;
  }}
  const grid = document.getElementById("m-grid");
  if (grid && !mediaItems.length) grid.innerHTML = `<div class="glass muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Betöltés (helyi + Save Vault)..." : "Loading (local + Save Vault)..."}}</div>`;
  try {{
    const r = await fetch("/api/media");
    if (r.status === 401) {{ location.reload(); return; }}
    mediaItems = await r.json();
    const validIds = new Set(mediaItems.map(m => m.id));
    for (const id of [...selectedMediaIds]) {{
      if (!validIds.has(id)) selectedMediaIds.delete(id);
    }}
    const sel = document.getElementById("game-filter");
    if (sel) {{
      const games = [...new Set(mediaItems.map(m => m.gameTitle || "PrimeStation"))].sort();
      const prev = gameFilter;
      sel.innerHTML = `<option value="all">${{IS_HU ? "Összes játék" : "All Games"}} (${{mediaItems.length}})</option>` +
        games.map(g => `<option value="${{esc(g)}}">${{esc(g)}}</option>`).join("");
      sel.value = games.includes(prev) ? prev : "all";
      gameFilter = sel.value;
    }}
    renderMedia();
  }} catch {{}}
}}
document.getElementById("game-filter")?.addEventListener("change", e => {{ gameFilter = e.target.value; renderMedia(); }});
document.getElementById("media-sel-toggle")?.addEventListener("click", () => {{
  mediaSelectMode = !mediaSelectMode;
  if (!mediaSelectMode) selectedMediaIds.clear();
  updateMediaSelectBar();
  renderMedia();
}});
document.getElementById("media-sel-all")?.addEventListener("click", () => {{
  const list = window.__filteredMedia || [];
  const allSelected = list.length > 0 && list.every(m => selectedMediaIds.has(m.id));
  if (allSelected) list.forEach(m => selectedMediaIds.delete(m.id));
  else list.forEach(m => selectedMediaIds.add(m.id));
  updateMediaSelectBar();
  renderMedia();
}});
document.getElementById("media-sel-clear")?.addEventListener("click", () => {{
  selectedMediaIds.clear();
  mediaSelectMode = false;
  updateMediaSelectBar();
  renderMedia();
}});
document.getElementById("media-del-selected")?.addEventListener("click", () => {{
  const ids = [...selectedMediaIds];
  if (!ids.length) return;
  const anyVault = mediaItems.some(m => selectedMediaIds.has(m.id) && m.hasVault);
  openConfirm({{
    title: IS_HU ? `${{ids.length}} média elem végleges törlése` : `Delete ${{ids.length}} Media Items Permanently`,
    desc: anyVault
      ? (IS_HU ? `Biztosan törlöd a kijelölt ${{ids.length}} képet/videót? A helyi fájlok ÉS a Save Vault példányok is véglegesen törlődnek.` : `Permanently delete ${{ids.length}} selected items? Both local files AND Save Vault copies will be removed.`)
      : (IS_HU ? `Biztosan törlöd a kijelölt ${{ids.length}} képet/videót?` : `Permanently delete ${{ids.length}} selected items?`),
    showCheck: false,
    onConfirm: async () => {{
      const r = await fetch("/api/media/delete-batch", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ ids }}),
      }});
      if (r.ok) {{
        const j = await r.json().catch(() => ({{}}));
        selectedMediaIds.clear();
        mediaSelectMode = false;
        showToast(IS_HU ? `${{j.deleted || ids.length}} elem sikeresen törölve!` : `${{j.deleted || ids.length}} item(s) deleted!`);
        await loadMedia();
      }} else {{
        showToast(IS_HU ? "Csoportos törlés sikertelen." : "Batch delete failed.");
      }}
    }}
  }});
}});

function renderSavesView(grid) {{
  updateMediaSelectBar();
  if (savesLoading && !savesPayload) {{
    grid.innerHTML = `<div class="glass muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Játékmentések beolvasása..." : "Scanning game saves..."}}</div>`;
    return;
  }}
  const p = savesPayload || {{ gameSaves: [], profileId: "Player", saveSyncEnabled: false, vaultEnabled: false }};
  const list = (p.gameSaves || []).filter(s => gameFilter === "all" || (s.gameTitle || "") === gameFilter);
  const header = `<div class="glass" style="grid-column:1/-1;display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;">
    <div>
      <strong style="font-size:.98rem;">🎮 ${{IS_HU ? "Játékmentések" : "Game Saves"}} (${{list.length}})</strong>
      <div class="muted" style="margin-top:3px;">${{IS_HU
        ? `Aktív profil: <b>${{esc(p.profileId)}}</b> • Automatikus profil-szinkron: <b>${{p.saveSyncEnabled ? "Bekapcsolva" : "Kikapcsolva"}}</b> • Save Vault: <b>${{p.vaultEnabled ? (p.vaultBackend || "Aktív").toUpperCase() : "Helyi Vault"}}</b>`
        : `Active Profile: <b>${{esc(p.profileId)}}</b> • Auto Profile Sync: <b>${{p.saveSyncEnabled ? "Enabled" : "Disabled"}}</b> • Save Vault: <b>${{p.vaultEnabled ? (p.vaultBackend || "Active").toUpperCase() : "Local Vault"}}</b>`}}</div>
    </div>
    <span class="pill ${{p.saveSyncEnabled ? "seed" : "pause"}}">${{p.saveSyncEnabled ? (IS_HU ? "● Profilváltáskor backupol" : "● Backs up on profile switch") : (IS_HU ? "○ Csak kézi mentés" : "○ Manual backup only")}}</span>
  </div>`;
  if (!list.length) {{
    grid.innerHTML = header + `<div class="glass muted" style="grid-column:1/-1;text-align:center;padding:28px;">${{IS_HU ? "Még nincs mentett játékmentés ehhez a profilhoz." : "No saved game backups found for this profile yet."}}</div>`;
    return;
  }}
  grid.innerHTML = header + list.map(s => {{
    const isVault = s.storageKind === "vault";
    const badge = isVault
      ? `<span class="badge-vault">☁ Vault (${{esc((s.backend || "NAS").toUpperCase())}})</span>`
      : `<span class="badge-local">💾 ${{IS_HU ? "Helyi Profil" : "Local Profile"}}</span>`;
    const chips = (s.sampleFiles || []).slice(0, 6).map(fn => `<span class="save-chip">${{esc(fn)}}</span>`).join("");
    const more = s.fileCount > (s.sampleFiles || []).length ? `<span class="save-chip">+${{s.fileCount - (s.sampleFiles || []).length}}</span>` : "";
    return `<div class="save-card">
      <div class="row" style="justify-content:space-between;align-items:flex-start;gap:10px;">
        <div style="min-width:0;flex:1;">
          <div style="font-weight:900;font-size:.98rem;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${{esc(s.gameTitle)}}</div>
          <div class="muted" style="margin-top:2px;">👤 ${{esc(s.profileId)}} • ${{s.fileCount}} ${{IS_HU ? "fájl" : "files"}} • ${{fmtSize(s.sizeBytes)}} • ${{new Date(s.updatedAt).toLocaleString()}}</div>
        </div>
        ${{badge}}
      </div>
      ${{s.sourceDir ? `<div class="muted" style="font-family:ui-monospace,monospace;font-size:.71rem;word-break:break-all;opacity:.72;">📁 ${{esc(s.sourceDir)}}</div>` : ""}}
      ${{chips ? `<div class="save-chips">${{chips}}${{more}}</div>` : ""}}
    </div>`;
  }}).join("");
}}

function renderBackupsView(grid) {{
  updateMediaSelectBar();
  if (savesLoading && !savesPayload) {{
    grid.innerHTML = `<div class="glass muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Backupok betöltése..." : "Loading backups..."}}</div>`;
    return;
  }}
  const p = savesPayload || {{ systemBackups: [], safetyBackups: [], profileId: "Player", vaultEnabled: false }};
  const sysList = p.systemBackups || [];
  const safList = p.safetyBackups || [];

  const header = `<div class="glass" style="grid-column:1/-1;display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;">
    <div>
      <strong style="font-size:.98rem;">🗄 ${{IS_HU ? "PrimeStation Rendszer- és Biztonsági Backupok" : "PrimeStation System & Safety Backups"}} (${{sysList.length + safList.length}})</strong>
      <div class="muted" style="margin-top:3px;">${{IS_HU
        ? "Beállítások, könyvtár, trófeák, profilok és visszaállítás előtti _safety biztonsági pillanatképek külön áttekintve."
        : "PrimeStation settings, library, trophies, profiles, and pre-restore _safety snapshots shown separately."}}</div>
    </div>
    <button class="btn sky" onclick="triggerRemoteConfigBackup()">☁ ${{IS_HU ? "Konfig Backup most" : "Backup Config Now"}}</button>
  </div>`;

  let html = header;
  html += `<div style="grid-column:1/-1;font-size:.78rem;font-weight:900;letter-spacing:.1em;text-transform:uppercase;color:#93c5fd;margin-top:4px;">⚙ ${{IS_HU ? "Rendszer & Konfiguráció Backupok" : "System & Configuration Backups"}} (${{sysList.length}})</div>`;
  if (!sysList.length) {{
    html += `<div class="glass muted" style="grid-column:1/-1;text-align:center;padding:18px;">${{IS_HU ? "Még nincs PrimeStation rendszer backup. Kattints a fenti gombra az azonnali mentéshez!" : "No PrimeStation system backups yet. Click Backup Config Now above!"}}</div>`;
  }} else {{
    html += sysList.map(b => {{
      const isVault = b.storageKind === "vault";
      const badge = isVault
        ? `<span class="badge-vault">☁ Vault (${{esc((b.backend || "NAS").toUpperCase())}})</span>`
        : `<span class="badge-local">💾 ${{IS_HU ? "Helyi Vault" : "Local Vault"}}</span>`;
      const chips = (b.includedFiles || []).map(fn => `<span class="save-chip">${{esc(fn)}}</span>`).join("");
      return `<div class="save-card">
        <div class="row" style="justify-content:space-between;align-items:flex-start;gap:10px;">
          <div style="min-width:0;flex:1;">
            <div style="font-weight:900;font-size:.96rem;color:#fff;">${{esc(b.title)}}</div>
            <div class="muted" style="margin-top:2px;">👤 ${{esc(b.profileId)}} • ${{b.fileCount}} ${{IS_HU ? "fájl" : "files"}} • ${{fmtSize(b.sizeBytes)}} • ${{new Date(b.updatedAt).toLocaleString()}}</div>
          </div>
          ${{badge}}
        </div>
        <div class="muted" style="font-family:ui-monospace,monospace;font-size:.7rem;word-break:break-all;opacity:.7;">📁 ${{esc(b.backupPath)}}</div>
        ${{chips ? `<div class="save-chips">${{chips}}</div>` : ""}}
      </div>`;
    }}).join("");
  }}

  html += `<div style="grid-column:1/-1;font-size:.78rem;font-weight:900;letter-spacing:.1em;text-transform:uppercase;color:#fcd34d;margin-top:8px;">🛡 ${{IS_HU ? "Automatikus Biztonsági Pillanatképek (_safety)" : "Automatic Safety Snapshots (_safety)"}} (${{safList.length}})</div>`;
  if (!safList.length) {{
    html += `<div class="glass muted" style="grid-column:1/-1;text-align:center;padding:18px;">${{IS_HU ? "Nincs _safety biztonsági pillanatkép (automatikusan készül minden mentés-visszaállítás előtt)." : "No _safety snapshots yet (created automatically before any game save restore)."}}</div>`;
  }} else {{
    html += safList.map(s => {{
      const chips = (s.sampleFiles || []).slice(0, 6).map(fn => `<span class="save-chip">${{esc(fn)}}</span>`).join("");
      return `<div class="save-card">
        <div class="row" style="justify-content:space-between;align-items:flex-start;gap:10px;">
          <div style="min-width:0;flex:1;">
            <div style="font-weight:900;font-size:.96rem;color:#fff;">${{esc(s.gameTitle)}}</div>
            <div class="muted" style="margin-top:2px;">${{s.fileCount}} ${{IS_HU ? "fájl" : "files"}} • ${{fmtSize(s.sizeBytes)}} • ${{new Date(s.updatedAt).toLocaleString()}}</div>
          </div>
          <span class="badge-wait">🛡 _safety</span>
        </div>
        ${{chips ? `<div class="save-chips">${{chips}}</div>` : ""}}
      </div>`;
    }}).join("");
  }}
  grid.innerHTML = html;
}}

function renderMedia() {{
  const grid = document.getElementById("m-grid");
  if (mediaFilter === "saves") {{ renderSavesView(grid); return; }}
  if (mediaFilter === "backups") {{ renderBackupsView(grid); return; }}
  updateMediaSelectBar();
  const filtered = mediaItems.filter(m => {{
    if (mediaFilter === "screenshot" && m.kind !== "screenshot") return false;
    if (mediaFilter === "video" && m.kind !== "video") return false;
    if (mediaFilter === "local" && !m.hasLocal) return false;
    if (mediaFilter === "vault" && !m.hasVault) return false;
    if (gameFilter !== "all" && (m.gameTitle || "PrimeStation") !== gameFilter) return false;
    return true;
  }});
  window.__filteredMedia = filtered;
  if (!filtered.length) {{
    grid.innerHTML = `<div class="glass muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Nincs megjeleníthető kép vagy videó." : "No screenshots or clips yet."}}</div>`;
    return;
  }}
  grid.innerHTML = filtered.map((m, idx) => {{
    const isVid = m.kind === "video";
    const idEnc = encodeURIComponent(m.id);
    const idJs = JSON.stringify(m.id).replace(/"/g, "&quot;");
    const isSel = selectedMediaIds.has(m.id);
    const badges = [];
    if (m.hasVault) badges.push(`<span class="badge-vault">☁ Vault</span>`);
    if (m.pendingUpload) badges.push(`<span class="badge-wait">⏳ ${{IS_HU ? "Feltöltésre vár" : "Pending"}}</span>`);
    else if (m.hasLocal) badges.push(`<span class="badge-local">💾 ${{IS_HU ? "Helyi" : "Local"}}</span>`);
    return `<div class="m-card${{isSel ? " selected" : ""}}" data-mid="${{esc(m.id)}}">
      <div class="m-thumb" onclick="onMediaCardClick(${{idx}}, ${{idJs}})">
        <button type="button" class="m-check" title="${{IS_HU ? "Kijelölés" : "Select"}}" onclick="toggleMediaSelection(${{idJs}}, event)">${{isSel ? "✓" : ""}}</button>
        <img src="/api/media/${{idEnc}}/thumb" onerror="this.style.display='none'" loading="lazy" />
        ${{isVid ? `<div class="m-play-orb">▶</div>` : ""}}
        <span class="badge">${{isVid ? "🎬 " + (m.durationSecs || 30) + "s" : "📷 " + (m.width && m.height ? m.width + "×" + m.height : "IMG")}}</span>
        <div class="badge-right">${{badges.join("")}}</div>
      </div>
      <div class="m-meta">
        <div style="min-width:0;flex:1;">
          <div class="t">${{esc(m.gameTitle || "PrimeStation")}}</div>
          <small>${{fmtSize(m.sizeBytes)}} • ${{new Date(m.createdAt).toLocaleString()}}</small>
        </div>
        <div class="row" style="gap:6px;flex-wrap:nowrap;">
          <a class="btn sky" style="padding:7px 12px;font-size:.8rem;" href="/api/media/${{idEnc}}/file?download=1" download>↓</a>
          <button class="btn danger" style="padding:7px 12px;font-size:.8rem;" onclick="askDeleteMedia(${{idx}})">🗑</button>
        </div>
      </div>
    </div>`;
  }}).join("");
}}
function askDeleteMedia(idx, closePreviewAfter = false) {{
  const m = (window.__filteredMedia || [])[idx];
  if (!m) return;
  openConfirm({{
    title: IS_HU ? "Média végleges törlése" : "Delete Media Permanently",
    desc: `${{m.gameTitle || "PrimeStation"}} — ${{m.fileName}}${{m.hasVault ? (IS_HU ? " (helyben és a Save Vault-ból is törlődik)" : " (deletes locally and from Save Vault)") : ""}}`,
    showCheck: false,
    onConfirm: async () => {{
      const r = await fetch(`/api/media/${{encodeURIComponent(m.id)}}/delete`, {{ method: "POST" }});
      if (r.ok) {{
        showToast(IS_HU ? "Média sikeresen törölve!" : "Media deleted!");
        if (closePreviewAfter) closePreview();
        await loadMedia();
      }} else showToast(IS_HU ? "Törlés sikertelen." : "Delete failed.");
    }}
  }});
}}

// === PRIMEPLAYER WEB (Keyboard Shortcuts + Mobile Touch Gestures + Auto-Hide HUD) ===
let activeVideoEl = null;
const SPEEDS = [0.5, 1, 1.25, 1.5, 2];
let speedIdx = 1;
let hudHideTimer = null;
let lastTapTime = 0;
let lastTapSide = "";
let touchStartX = 0;

function showPrimeHud(keepOpen = false) {{
  const sh = document.getElementById("pp-shell");
  if (!sh) return;
  sh.classList.remove("hud-hidden");
  clearTimeout(hudHideTimer);
  if (!keepOpen && activeVideoEl && !activeVideoEl.paused) {{
    hudHideTimer = setTimeout(() => {{
      if (activeVideoEl && !activeVideoEl.paused) sh.classList.add("hud-hidden");
    }}, 2800);
  }}
}}
function flashSeekIndicator(side, label) {{
  const el = document.getElementById(side === "left" ? "pp-flash-l" : "pp-flash-r");
  if (!el) return;
  el.textContent = label;
  el.classList.add("show");
  clearTimeout(el._t);
  el._t = setTimeout(() => el.classList.remove("show"), 650);
}}
function seekBy(deltaSec) {{
  if (!activeVideoEl) return;
  activeVideoEl.currentTime = Math.max(0, Math.min(activeVideoEl.duration || 99999, activeVideoEl.currentTime + deltaSec));
  flashSeekIndicator(deltaSec < 0 ? "left" : "right", deltaSec < 0 ? `⏪ ${{deltaSec}}s` : `+${{deltaSec}}s ⏩`);
  showPrimeHud();
}}

function bindVideoControls(vid) {{
  activeVideoEl = vid;
  speedIdx = 1;
  const bar = document.getElementById("v-controls");
  const playBtn = document.getElementById("v-play");
  const track = document.getElementById("pp-track");
  const prog = document.getElementById("pp-prog");
  const bufBar = document.getElementById("pp-buf");
  const hoverTime = document.getElementById("pp-hover-time");
  const timeEl = document.getElementById("v-time");
  const muteBtn = document.getElementById("v-mute");
  const volIn = document.getElementById("v-vol");
  const speedBtn = document.getElementById("v-speed");
  const loopBtn = document.getElementById("v-loop");
  const pipBtn = document.getElementById("v-pip");
  const shell = document.getElementById("pp-shell");
  bar.classList.remove("hidden");
  speedBtn.textContent = "1×";
  loopBtn.classList.toggle("active", Boolean(vid.loop));

  const sync = () => {{
    if (!vid) return;
    playBtn.textContent = vid.paused ? "▶" : "❚❚";
    const dur = vid.duration || 0, cur = vid.currentTime || 0;
    const pct = dur > 0 ? Math.min(100, (cur / dur) * 100) : 0;
    if (prog) prog.style.width = pct.toFixed(2) + "%";
    if (bufBar && dur > 0 && vid.buffered.length) {{
      const bEnd = vid.buffered.end(vid.buffered.length - 1);
      bufBar.style.width = Math.min(100, (bEnd / dur) * 100).toFixed(2) + "%";
    }}
    timeEl.textContent = `${{fmtTime(cur)}} / ${{fmtTime(dur)}}`;
    muteBtn.textContent = vid.muted || vid.volume === 0 ? "🔇" : "🔊";
    volIn.value = String(vid.muted ? 0 : vid.volume);
    if (vid.paused) showPrimeHud(true);
  }};

  // Interactive scrub bar (Mouse + Touch drag + hover timestamp preview!)
  let scrubbing = false;
  const scrubAt = (clientX, commit) => {{
    if (!track || !vid.duration) return;
    const r = track.getBoundingClientRect();
    const frac = Math.min(1, Math.max(0, (clientX - r.left) / Math.max(1, r.width)));
    const targetSec = frac * vid.duration;
    if (hoverTime) {{
      hoverTime.style.display = "block";
      hoverTime.style.left = (frac * 100).toFixed(1) + "%";
      hoverTime.textContent = fmtTime(targetSec);
    }}
    if (commit) {{
      vid.currentTime = targetSec;
      sync();
    }}
  }};
  track.onpointerdown = e => {{ scrubbing = true; track.setPointerCapture?.(e.pointerId); scrubAt(e.clientX, true); showPrimeHud(true); }};
  track.onpointermove = e => {{ scrubAt(e.clientX, scrubbing); }};
  track.onpointerup = () => {{ scrubbing = false; if (hoverTime) hoverTime.style.display = "none"; showPrimeHud(); }};
  track.onpointerleave = () => {{ if (!scrubbing && hoverTime) hoverTime.style.display = "none"; }};

  // Mobile double-tap left/right = ±10s, single-tap = toggle play/HUD
  vid.onclick = e => {{
    const now = Date.now();
    const r = vid.getBoundingClientRect();
    const frac = (e.clientX - r.left) / Math.max(1, r.width);
    const side = frac < 0.35 ? "left" : frac > 0.65 ? "right" : "center";
    if (now - lastTapTime < 300 && side === lastTapSide && side !== "center") {{
      lastTapTime = 0;
      seekBy(side === "left" ? -10 : 10);
      return;
    }}
    lastTapTime = now;
    lastTapSide = side;
    if (shell.classList.contains("hud-hidden")) {{
      showPrimeHud();
    }} else {{
      vid.paused ? vid.play() : vid.pause();
      showPrimeHud();
    }}
  }};

  vid.addEventListener("timeupdate", sync);
  vid.addEventListener("progress", sync);
  vid.addEventListener("loadedmetadata", sync);
  vid.addEventListener("play", () => {{ sync(); showPrimeHud(); }});
  vid.addEventListener("pause", () => {{ sync(); showPrimeHud(true); }});
  playBtn.onclick = () => {{ vid.paused ? vid.play() : vid.pause(); showPrimeHud(); }};
  document.getElementById("v-back10").onclick = () => seekBy(-10);
  document.getElementById("v-fwd10").onclick = () => seekBy(10);
  muteBtn.onclick = () => {{ vid.muted = !vid.muted; sync(); showPrimeHud(); }};
  volIn.oninput = () => {{ vid.volume = Number(volIn.value); vid.muted = vid.volume === 0; sync(); showPrimeHud(); }};
  speedBtn.onclick = () => {{ speedIdx = (speedIdx + 1) % SPEEDS.length; vid.playbackRate = SPEEDS[speedIdx]; speedBtn.textContent = SPEEDS[speedIdx] + "×"; showPrimeHud(); }};
  loopBtn.onclick = () => {{ vid.loop = !vid.loop; loopBtn.classList.toggle("active", vid.loop); showPrimeHud(); }};
  pipBtn.onclick = async () => {{ try {{ if (document.pictureInPictureElement) await document.exitPictureInPicture(); else if (vid.requestPictureInPicture) await vid.requestPictureInPicture(); }} catch {{}} }};
  document.getElementById("v-fs").onclick = () => {{ if (document.fullscreenElement) document.exitFullscreen(); else shell.requestFullscreen?.(); }};
  shell.onmousemove = () => showPrimeHud();
  sync();
  showPrimeHud();
}}

function openPreviewIdx(idx) {{
  const list = window.__filteredMedia || [];
  if (!list.length) return;
  activePreviewIdx = ((idx % list.length) + list.length) % list.length;
  const m = list[activePreviewIdx];
  const idEnc = encodeURIComponent(m.id);
  const modal = document.getElementById("preview-modal");
  const body = document.getElementById("preview-body");
  const zoomBtn = document.getElementById("preview-zoom-btn");
  activeVideoEl = null;
  showPrimeHud(true);
  document.getElementById("preview-title").textContent = `${{m.gameTitle || "PrimeStation"}} (${{activePreviewIdx + 1}} / ${{list.length}})`;
  document.getElementById("preview-sub").textContent = `${{m.fileName}}${{m.sizeBytes ? " • " + fmtSize(m.sizeBytes) : ""}}${{m.hasVault ? " • Save Vault" : ""}}${{m.hasLocal ? (IS_HU ? " • Helyi" : " • Local") : ""}}`;
  const dl = document.getElementById("preview-dl");
  dl.href = `/api/media/${{idEnc}}/file?download=1`;
  dl.download = m.fileName;
  document.getElementById("preview-del-btn").onclick = () => askDeleteMedia(activePreviewIdx, true);
  if (m.kind === "video") {{
    zoomBtn.classList.add("hidden");
    body.innerHTML = `<video id="active-player" src="/api/media/${{idEnc}}/file" poster="/api/media/${{idEnc}}/thumb" autoplay playsinline></video>`;
    const vid = document.getElementById("active-player");
    if (vid) bindVideoControls(vid);
  }} else {{
    document.getElementById("v-controls").classList.add("hidden");
    zoomBtn.classList.remove("hidden");
    body.innerHTML = `<img id="active-photo" src="/api/media/${{idEnc}}/file" alt="" />`;
    const img = document.getElementById("active-photo");
    const toggleZoom = () => img?.classList.toggle("zoomed");
    img?.addEventListener("dblclick", toggleZoom);
    img?.addEventListener("click", toggleZoom);
    zoomBtn.onclick = toggleZoom;
  }}
  modal.classList.add("open");
}}
function closePreview() {{
  clearTimeout(hudHideTimer);
  activeVideoEl = null;
  activePreviewIdx = -1;
  if (document.fullscreenElement) document.exitFullscreen?.().catch(() => {{}});
  document.getElementById("preview-body").innerHTML = "";
  document.getElementById("v-controls").classList.add("hidden");
  document.getElementById("pp-shell")?.classList.remove("hud-hidden");
  document.getElementById("preview-modal").classList.remove("open");
}}
document.getElementById("preview-close")?.addEventListener("click", closePreview);
document.getElementById("preview-prev")?.addEventListener("click", () => openPreviewIdx(activePreviewIdx - 1));
document.getElementById("preview-next")?.addEventListener("click", () => openPreviewIdx(activePreviewIdx + 1));
document.getElementById("preview-modal")?.addEventListener("click", e => {{ if (e.target.id === "preview-modal") closePreview(); }});

// Mobile swipe left/right on photo viewer for next/prev!
const ppShellEl = document.getElementById("pp-shell");
ppShellEl?.addEventListener("touchstart", e => {{ if (e.touches[0]) touchStartX = e.touches[0].clientX; }}, {{ passive: true }});
ppShellEl?.addEventListener("touchend", e => {{
  if (activeVideoEl || !e.changedTouches[0]) return;
  const dx = e.changedTouches[0].clientX - touchStartX;
  if (Math.abs(dx) > 65) openPreviewIdx(activePreviewIdx + (dx < 0 ? 1 : -1));
}}, {{ passive: true }});

document.addEventListener("keydown", e => {{
  if (document.getElementById("confirm-modal").classList.contains("open")) {{ if (e.key === "Escape") document.getElementById("confirm-cancel").click(); return; }}
  if (document.getElementById("game-modal").classList.contains("open")) {{ if (e.key === "Escape") document.getElementById("game-modal").classList.remove("open"); return; }}
  if (!document.getElementById("preview-modal").classList.contains("open")) return;
  const k = e.key.toLowerCase();
  if (e.key === "Escape") {{ closePreview(); return; }}
  if (k === "n") {{ openPreviewIdx(activePreviewIdx + 1); return; }}
  if (k === "p") {{ openPreviewIdx(activePreviewIdx - 1); return; }}
  if (activeVideoEl) {{
    if (e.key === " " || k === "k") {{ e.preventDefault(); activeVideoEl.paused ? activeVideoEl.play() : activeVideoEl.pause(); showPrimeHud(); }}
    else if (e.key === "ArrowLeft") {{ e.preventDefault(); seekBy(-5); }}
    else if (e.key === "ArrowRight") {{ e.preventDefault(); seekBy(5); }}
    else if (k === "j") {{ e.preventDefault(); seekBy(-10); }}
    else if (k === "l") {{ e.preventDefault(); seekBy(10); }}
    else if (e.key === "ArrowUp") {{ e.preventDefault(); activeVideoEl.volume = Math.min(1, activeVideoEl.volume + 0.1); activeVideoEl.muted = false; showPrimeHud(); }}
    else if (e.key === "ArrowDown") {{ e.preventDefault(); activeVideoEl.volume = Math.max(0, activeVideoEl.volume - 0.1); showPrimeHud(); }}
    else if (k === "m") {{ activeVideoEl.muted = !activeVideoEl.muted; showPrimeHud(); }}
    else if (k === "f") {{ const sh = document.getElementById("pp-shell"); if (document.fullscreenElement) document.exitFullscreen(); else sh.requestFullscreen?.(); }}
  }} else {{
    if (e.key === "ArrowLeft") openPreviewIdx(activePreviewIdx - 1);
    else if (e.key === "ArrowRight") openPreviewIdx(activePreviewIdx + 1);
    else if (k === "z") document.getElementById("active-photo")?.classList.toggle("zoomed");
  }}
}});
document.querySelectorAll("[data-mf]").forEach(btn => {{
  btn.addEventListener("click", () => {{
    mediaFilter = btn.getAttribute("data-mf");
    document.querySelectorAll("[data-mf]").forEach(b => b.classList.toggle("active", b === btn));
    if ((mediaFilter === "saves" || mediaFilter === "backups") && !savesPayload) {{
      loadSavesAndBackups();
    }}
    renderMedia();
  }});
}});
document.querySelectorAll("[data-msize]").forEach(btn => {{
  btn.addEventListener("click", () => {{
    const sz = btn.getAttribute("data-msize");
    document.querySelectorAll("[data-msize]").forEach(b => b.classList.toggle("active", b === btn));
    const g = document.getElementById("m-grid");
    if (g) {{
      g.classList.remove("size-m", "size-xl");
      if (sz === "m") g.classList.add("size-m");
      if (sz === "xl") g.classList.add("size-xl");
    }}
  }});
}});
document.getElementById("refresh-media-btn")?.addEventListener("click", loadMedia);

// === ULTRA-ZERO-LATENCY WEBRTC UDP LIVE STREAMING + UDP DATACHANNEL KBM / GAMEPAD ===
let lsAbort = null;
let lsPc = null;
let lsDataChannel = null;
let lsTransport = "mse";
let lsPrevRtcBytes = 0;
let lsPrevRtcJbDelay = 0;
let lsPrevRtcJbEmitted = 0;
let lsStreaming = false;
let lsLatRaf = 0;
let lsKbmEnabled = true;
let lsConfig = {{ mode: "transcode", codec: "h264", resolution: "1080p", fps: 60, bitrateMbps: 12, allowGamepad: true }};
let gpRafId = 0;
let gpLastSig = "";
let gpLastSentMs = 0;
let gpInFlight = false;
let kbmQueue = [];
let kbmFlushRaf = 0;
let kbmPendingMove = null;
let kbmPendingRelX = 0;
let kbmPendingRelY = 0;

function flushKbmQueue() {{
  kbmFlushRaf = 0;
  if (!lsStreaming || !lsKbmEnabled || !lsConfig.allowGamepad) {{
    kbmQueue.length = 0;
    kbmPendingMove = null;
    kbmPendingRelX = 0;
    kbmPendingRelY = 0;
    return;
  }}
  const events = kbmQueue.splice(0, 32);
  if (kbmPendingMove) {{
    events.push(kbmPendingMove);
    kbmPendingMove = null;
  }}
  if (kbmPendingRelX !== 0 || kbmPendingRelY !== 0) {{
    events.push({{ kind: "rel", dx: Math.round(kbmPendingRelX), dy: Math.round(kbmPendingRelY) }});
    kbmPendingRelX = 0;
    kbmPendingRelY = 0;
  }}
  if (!events.length) return;
  const body = JSON.stringify({{ events }});
  // Primary: <1ms unordered UDP WebRTC DataChannel! Fallback: HTTP POST when in MSE mode.
  if (lsDataChannel && lsDataChannel.readyState === "open") {{
    try {{ lsDataChannel.send(body); return; }} catch {{}}
  }}
  fetch("/api/stream/input", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body,
    keepalive: true,
  }}).catch(() => {{}});
}}

function sendKbmImmediate(ev) {{
  if (!lsStreaming || !lsKbmEnabled || !lsConfig.allowGamepad) return;
  kbmQueue.push(ev);
  flushKbmQueue();
}}

function queueKbmMove(ev) {{
  if (!lsStreaming || !lsKbmEnabled || !lsConfig.allowGamepad) return;
  if (ev.kind === "move") kbmPendingMove = ev;
  else if (ev.kind === "rel") {{ kbmPendingRelX += ev.dx; kbmPendingRelY += ev.dy; }}
  if (!kbmFlushRaf) kbmFlushRaf = requestAnimationFrame(flushKbmQueue);
}}

function getVideoNormCoords(e) {{
  const vid = document.getElementById("ls-video");
  if (!vid) return null;
  const r = vid.getBoundingClientRect();
  const vw = vid.videoWidth || r.width || 16;
  const vh = vid.videoHeight || r.height || 9;
  const vidAspect = vw / vh;
  const boxAspect = r.width / Math.max(1, r.height);
  let drawW = r.width, drawH = r.height, offX = 0, offY = 0;
  if (boxAspect > vidAspect) {{
    drawW = r.height * vidAspect;
    offX = (r.width - drawW) / 2;
  }} else {{
    drawH = r.width / vidAspect;
    offY = (r.height - drawH) / 2;
  }}
  const nx = Math.min(1, Math.max(0, (e.clientX - r.left - offX) / Math.max(1, drawW)));
  const ny = Math.min(1, Math.max(0, (e.clientY - r.top - offY) / Math.max(1, drawH)));
  return {{ x: Math.round(nx * 10000) / 10000, y: Math.round(ny * 10000) / 10000 }};
}}

function bindStreamKbmEvents() {{
  const stage = document.getElementById("ls-stage");
  const vid = document.getElementById("ls-video");
  if (!stage || !vid || stage.dataset.kbmBound) return;
  stage.dataset.kbmBound = "1";

  stage.addEventListener("contextmenu", e => {{ if (lsStreaming && lsKbmEnabled) e.preventDefault(); }});
  stage.addEventListener("mousemove", e => {{
    if (!lsStreaming || !lsKbmEnabled || !lsConfig.allowGamepad) return;
    if (document.pointerLockElement === stage || document.pointerLockElement === vid) {{
      if (e.movementX || e.movementY) queueKbmMove({{ kind: "rel", dx: e.movementX, dy: e.movementY }});
    }} else {{
      const p = getVideoNormCoords(e);
      if (p) queueKbmMove({{ kind: "move", x: p.x, y: p.y }});
    }}
  }});
  stage.addEventListener("mousedown", e => {{
    if (!lsStreaming || !lsKbmEnabled || !lsConfig.allowGamepad) return;
    stage.focus({{ preventScroll: true }});
    e.preventDefault();
    if (document.pointerLockElement !== stage && document.pointerLockElement !== vid) {{
      const p = getVideoNormCoords(e);
      if (p) kbmQueue.push({{ kind: "move", x: p.x, y: p.y }});
    }}
    sendKbmImmediate({{ kind: "mousedown", button: e.button }});
  }});
  window.addEventListener("mouseup", e => {{
    if (!lsStreaming || !lsKbmEnabled || !lsConfig.allowGamepad) return;
    if (document.activeElement === stage || document.pointerLockElement === stage || e.target === vid) {{
      sendKbmImmediate({{ kind: "mouseup", button: e.button }});
    }}
  }});
  stage.addEventListener("wheel", e => {{
    if (!lsStreaming || !lsKbmEnabled || !lsConfig.allowGamepad) return;
    e.preventDefault();
    const dy = Math.round(Math.sign(e.deltaY) * Math.min(360, Math.max(120, Math.abs(e.deltaY))));
    const dx = e.deltaX ? Math.round(Math.sign(e.deltaX) * 120) : 0;
    sendKbmImmediate({{ kind: "wheel", dx, dy }});
  }}, {{ passive: false }});

  window.addEventListener("keydown", e => {{
    if (activeTab !== "stream") return;
    const tag = (document.activeElement?.tagName || "").toUpperCase();
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
    // Live Stream Capture Hotkeys (when enabled in PrimeStation Settings):
    // F9 or Alt+S => Screenshot | F10 or Alt+R => Instant Replay (never forwarded to remote PC!)
    if (!e.repeat && (e.code === "F9" || (e.altKey && !e.ctrlKey && !e.metaKey && e.code === "KeyS"))) {{
      if (lsConfig.screenshotEnabled === true) {{
        e.preventDefault();
        e.stopPropagation();
        triggerStreamCaptureBtn("screenshot");
        return;
      }}
    }}
    if (!e.repeat && (e.code === "F10" || (e.altKey && !e.ctrlKey && !e.metaKey && e.code === "KeyR"))) {{
      if (lsConfig.replayEnabled === true) {{
        e.preventDefault();
        e.stopPropagation();
        triggerStreamCaptureBtn("replay");
        return;
      }}
    }}
    if (!lsStreaming || !lsKbmEnabled || !lsConfig.allowGamepad) return;
    // Allow Esc to unlock Pointer Lock cleanly while still forwarding in non-locked mode
    if (e.code === "Escape" && document.pointerLockElement) return;
    e.preventDefault();
    sendKbmImmediate({{ kind: "keydown", code: e.code }});
  }});
  window.addEventListener("keyup", e => {{
    if (!lsStreaming || !lsKbmEnabled || !lsConfig.allowGamepad || activeTab !== "stream") return;
    const tag = (document.activeElement?.tagName || "").toUpperCase();
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
    if ((e.code === "F9" || (e.altKey && e.code === "KeyS")) && lsConfig.screenshotEnabled === true) return;
    if ((e.code === "F10" || (e.altKey && e.code === "KeyR")) && lsConfig.replayEnabled === true) return;
    e.preventDefault();
    sendKbmImmediate({{ kind: "keyup", code: e.code }});
  }});
  window.addEventListener("blur", () => {{
    if (lsStreaming) sendKbmImmediate({{ kind: "releaseAll" }});
  }});
  document.addEventListener("pointerlockchange", () => {{
    const locked = Boolean(document.pointerLockElement);
    const btn = document.getElementById("ls-lock-btn");
    if (btn) {{
      btn.classList.toggle("active", locked);
      btn.textContent = locked ? "🎯 FPS LOCKED (ESC)" : "🎯 FPS";
    }}
  }});
}}
bindStreamKbmEvents();

document.getElementById("ls-kbm-btn")?.addEventListener("click", e => {{
  lsKbmEnabled = !lsKbmEnabled;
  e.currentTarget.classList.toggle("active", lsKbmEnabled);
  e.currentTarget.textContent = lsKbmEnabled ? "🖱+⌨️ ON" : "🖱+⌨️ OFF";
  if (!lsKbmEnabled && lsStreaming) {{
    fetch("/api/stream/input", {{ method: "POST", headers: {{ "Content-Type": "application/json" }}, body: JSON.stringify({{ kind: "releaseAll" }}) }}).catch(() => {{}});
  }}
}});
document.getElementById("ls-lock-btn")?.addEventListener("click", () => {{
  const stage = document.getElementById("ls-stage");
  if (!lsStreaming) {{ showToast(IS_HU ? "Előbb indítsd el az élő képet!" : "Start the live stream first!"); return; }}
  if (document.pointerLockElement) document.exitPointerLock?.();
  else stage?.requestPointerLock?.();
}});

let lsAudioMuted = false;
let lsAudioAbort = null;
let lsAudioCtx = null;
let lsAudioGain = null;
let lsAudioNextTime = 0;

function stopLiveAudio() {{
  if (lsAudioAbort) {{ try {{ lsAudioAbort.abort(); }} catch {{}} lsAudioAbort = null; }}
  if (lsAudioCtx) {{ try {{ lsAudioCtx.close(); }} catch {{}} lsAudioCtx = null; lsAudioGain = null; }}
  lsAudioNextTime = 0;
}}

async function startLiveAudio() {{
  stopLiveAudio();
  if (!lsStreaming || lsConfig.audioEnabled === false) return;
  const AC = window.AudioContext || window.webkitAudioContext;
  if (!AC) return;
  lsAudioAbort = new AbortController();
  try {{
    const resp = await fetch(`/api/stream/audio.pcm?t=${{Date.now()}}`, {{ signal: lsAudioAbort.signal }});
    if (!resp.ok || !resp.body) return;
    const sr = Number(resp.headers.get("x-audio-sample-rate")) || 48000;
    const ch = Number(resp.headers.get("x-audio-channels")) || 2;
    lsAudioCtx = new AC({{ sampleRate: sr, latencyHint: "interactive" }});
    lsAudioGain = lsAudioCtx.createGain();
    const vol = Number(document.getElementById("ls-vol")?.value ?? 1);
    lsAudioGain.gain.value = lsAudioMuted ? 0 : vol;
    lsAudioGain.connect(lsAudioCtx.destination);
    if (lsAudioCtx.state === "suspended") await lsAudioCtx.resume().catch(() => {{}});
    lsAudioNextTime = lsAudioCtx.currentTime + 0.035;

    const reader = resp.body.getReader();
    let leftover = new Uint8Array(0);
    const frameBytes = ch * 2; // stereo i16le = 4 bytes/frame
    while (lsStreaming && lsAudioCtx) {{
      const {{ value, done }} = await reader.read();
      if (done) break;
      if (!value || !value.byteLength) continue;
      let buf = value;
      if (leftover.byteLength) {{
        const merged = new Uint8Array(leftover.byteLength + value.byteLength);
        merged.set(leftover, 0);
        merged.set(value, leftover.byteLength);
        buf = merged;
      }}
      const usable = buf.byteLength - (buf.byteLength % frameBytes);
      leftover = buf.slice(usable);
      if (usable <= 0) continue;

      const frames = usable / frameBytes;
      const abuf = lsAudioCtx.createBuffer(ch, frames, sr);
      const view = new DataView(buf.buffer, buf.byteOffset, usable);
      const ch0 = abuf.getChannelData(0);
      const ch1 = ch > 1 ? abuf.getChannelData(1) : null;
      for (let i = 0; i < frames; i++) {{
        ch0[i] = view.getInt16(i * frameBytes, true) / 32768;
        if (ch1) ch1[i] = view.getInt16(i * frameBytes + 2, true) / 32768;
      }}
      const src = lsAudioCtx.createBufferSource();
      src.buffer = abuf;
      src.connect(lsAudioGain);
      const now = lsAudioCtx.currentTime;
      // Keep audio tightly locked to ~30ms latency (resync cleanly if it ever drifts > 140ms!)
      if (lsAudioNextTime < now || lsAudioNextTime - now > 0.14) {{
        lsAudioNextTime = now + 0.03;
      }}
      src.start(lsAudioNextTime);
      lsAudioNextTime += abuf.duration;
    }}
  }} catch {{}}
}}

document.getElementById("ls-audio-btn")?.addEventListener("click", e => {{
  lsAudioMuted = !lsAudioMuted;
  e.currentTarget.classList.toggle("active", !lsAudioMuted);
  e.currentTarget.textContent = lsAudioMuted ? "🔇" : "🔊";
  if (lsAudioGain && lsAudioCtx) {{
    const vol = Number(document.getElementById("ls-vol")?.value ?? 1);
    lsAudioGain.gain.setTargetAtTime(lsAudioMuted ? 0 : vol, lsAudioCtx.currentTime, 0.01);
    if (!lsAudioMuted && lsAudioCtx.state === "suspended") lsAudioCtx.resume().catch(() => {{}});
  }}
}});
document.getElementById("ls-vol")?.addEventListener("input", e => {{
  const v = Number(e.target.value);
  if (v > 0 && lsAudioMuted) {{
    lsAudioMuted = false;
    const ab = document.getElementById("ls-audio-btn");
    if (ab) {{ ab.classList.add("active"); ab.textContent = "🔊"; }}
  }}
  if (lsAudioGain && lsAudioCtx) {{
    lsAudioGain.gain.setTargetAtTime(lsAudioMuted ? 0 : v, lsAudioCtx.currentTime, 0.01);
  }}
}});
window.addEventListener("beforeunload", () => {{
  if (lsStreaming) {{
    try {{ navigator.sendBeacon("/api/stream/stop"); }} catch {{}}
  }}
}});

const ENCODER_PRESETS = {{
  cpu: [
    ["ultrafast", IS_HU ? "ultrafast (★ Alacsony késleltetés)" : "ultrafast (★ Low Latency)"],
    ["superfast", "superfast"],
    ["veryfast", "veryfast"],
    ["faster", "faster"],
    ["fast", "fast"],
    ["medium", "medium"],
  ],
  nvenc: [
    ["p1", IS_HU ? "p1 (Leggyorsabb)" : "p1 (Fastest)"],
    ["p2", IS_HU ? "p2 (★ Ajánlott)" : "p2 (★ Recommended)"],
    ["p3", "p3"],
    ["p4", IS_HU ? "p4 (Kiegyensúlyozott)" : "p4 (Balanced)"],
    ["p5", "p5"],
    ["p6", IS_HU ? "p6 (Minőség)" : "p6 (Quality)"],
  ],
  amf: [
    ["speed", IS_HU ? "Speed (★ Gyors)" : "Speed (★ Fast)"],
    ["balanced", IS_HU ? "Balanced (Kiegyensúlyozott)" : "Balanced"],
    ["quality", IS_HU ? "Quality (Minőség)" : "Quality"],
  ],
  qsv: [
    ["veryfast", IS_HU ? "veryfast (★ Gyors)" : "veryfast (★ Fast)"],
    ["faster", "faster"],
    ["fast", "fast"],
    ["medium", "medium"],
  ],
}};
const ENCODER_TUNES = {{
  cpu: [
    ["zerolatency", IS_HU ? "zerolatency (★ Alacsony késleltetés)" : "zerolatency (★ Low Latency)"],
    ["fastdecode", "fastdecode"],
    ["film", "film"],
    ["animation", "animation"],
    ["none", IS_HU ? "Nincs" : "None"],
  ],
  nvenc: [
    ["ll", IS_HU ? "LL (★ Alacsony késleltetés)" : "LL (★ Low Latency)"],
    ["ull", "ULL (Ultra Low Latency)"],
    ["hq", IS_HU ? "HQ (Magas minőség)" : "HQ (High Quality)"],
  ],
  amf: [
    ["ultralowlatency", "ultralowlatency (★)"],
    ["lowlatency", "lowlatency"],
    ["transcoding", "transcoding"],
  ],
  qsv: [
    ["low_power", "Low Power (★)"],
    ["normal", "Normal"],
  ],
}};

function syncEncoderDynamicDropdowns(enc, selectedPreset, selectedTune) {{
  const key = (enc === "cpu" || enc === "amf" || enc === "qsv") ? enc : "nvenc";
  const pSel = document.getElementById("ls-preset");
  const tSel = document.getElementById("ls-tune");
  const pLbl = document.getElementById("ls-preset-lbl");
  const tLbl = document.getElementById("ls-tune-lbl");
  const thWrap = document.getElementById("ls-threads-wrap");
  if (thWrap) thWrap.classList.toggle("hidden", key !== "cpu");
  if (pLbl) pLbl.textContent = key === "cpu" ? "CPU Preset (x264 / x265)" : key.toUpperCase() + " Preset";
  if (tLbl) tLbl.textContent = key === "cpu" ? (IS_HU ? "CPU Tune / Optimalizálás" : "CPU Tune") : key === "amf" ? "AMF Usage" : key === "qsv" ? "QSV Mode" : "NVENC Tune";
  if (pSel) {{
    const opts = ENCODER_PRESETS[key];
    pSel.innerHTML = opts.map(([v, l]) => `<option value="${{v}}">${{l}}</option>`).join("");
    pSel.value = opts.some(([v]) => v === selectedPreset) ? selectedPreset : opts[key === "nvenc" ? 1 : 0][0];
  }}
  if (tSel) {{
    const opts = ENCODER_TUNES[key];
    tSel.innerHTML = opts.map(([v, l]) => `<option value="${{v}}">${{l}}</option>`).join("");
    tSel.value = opts.some(([v]) => v === selectedTune) ? selectedTune : opts[0][0];
  }}
}}
document.getElementById("ls-encoder")?.addEventListener("change", e => {{
  syncEncoderDynamicDropdowns(e.target.value, null, null);
}});
syncEncoderDynamicDropdowns("auto", "p2", "ll");

function syncStreamCursorClass() {{
  const st = document.getElementById("ls-stage");
  if (!st) return;
  const wantCursor = lsConfig.showCursor === true;
  st.classList.toggle("hide-cursor", lsStreaming && !wantCursor);
}}

let lsCapBusy = false;
async function triggerStreamCaptureBtn(kind) {{
  if (lsCapBusy) return;
  const btn = document.getElementById(kind === "screenshot" ? "ls-shot-btn" : "ls-replay-btn");
  lsCapBusy = true;
  if (btn) btn.classList.add("sky");
  try {{
    await triggerRemoteCapture(kind);
  }} finally {{
    setTimeout(() => {{
      lsCapBusy = false;
      if (btn) btn.classList.remove("sky");
    }}, 500);
  }}
}}

function syncStreamCaptureControls() {{
  const shotBtn = document.getElementById("ls-shot-btn");
  const repBtn = document.getElementById("ls-replay-btn");
  const showShot = lsConfig.screenshotEnabled === true;
  const showRep = lsConfig.replayEnabled === true;
  if (shotBtn) {{
    shotBtn.classList.toggle("hidden", !showShot);
    shotBtn.title = IS_HU ? "Screenshot készítése (F9 / Alt+S)" : "Take Screenshot (F9 / Alt+S)";
  }}
  if (repBtn) {{
    repBtn.classList.toggle("hidden", !showRep);
    repBtn.title = IS_HU ? "Instant Replay mentése (F10 / Alt+R)" : "Save Instant Replay (F10 / Alt+R)";
  }}
}}

document.getElementById("ls-shot-btn")?.addEventListener("click", () => triggerStreamCaptureBtn("screenshot"));
document.getElementById("ls-replay-btn")?.addEventListener("click", () => triggerStreamCaptureBtn("replay"));
document.getElementById("ls-show-cursor")?.addEventListener("change", e => {{
  lsConfig.showCursor = Boolean(e.target.checked);
  syncStreamCursorClass();
}});

async function loadStreamConfig() {{
  if (!ALLOW_S) return;
  try {{
    const r = await fetch("/api/stream/config");
    if (!r.ok) return;
    const c = await r.json();
    lsConfig = c;
    const enc = c.encoder || "auto";
    document.getElementById("ls-encoder").value = enc;
    const scEl = document.getElementById("ls-scaler");
    if (scEl) scEl.value = c.scaler || "auto";
    syncEncoderDynamicDropdowns(enc, c.preset, c.tune);
    document.getElementById("ls-rc").value = c.rateControl || "cbr";
    const kfEl = document.getElementById("ls-kf");
    if (kfEl) kfEl.value = String(c.keyframeSec || 1);
    const thEl = document.getElementById("ls-threads");
    if (thEl) thEl.value = String(c.cpuThreads ?? 4);
    document.getElementById("ls-mode").value = c.mode || "transcode";
    document.getElementById("ls-codec").value = c.codec || "h264";
    document.getElementById("ls-res").value = c.resolution || "1080p";
    document.getElementById("ls-fps").value = String(c.fps || 60);
    const br = Math.round(c.bitrateMbps || 15);
    document.getElementById("ls-bitrate").value = String(br);
    document.getElementById("ls-br-lbl").textContent = br + " Mbit/s";
    document.getElementById("ls-audio-en").checked = c.audioEnabled !== false;
    document.getElementById("ls-audio-br").value = String(c.audioBitrateKbps || 192);
    document.getElementById("ls-allow-gp").checked = c.allowGamepad !== false;
    const curEl = document.getElementById("ls-show-cursor");
    if (curEl) curEl.checked = c.showCursor === true;
    syncStreamCursorClass();
    syncStreamCaptureControls();
    if (!c.ffmpegAvailable) {{
      document.getElementById("ls-status-pill").textContent = IS_HU ? "FFmpeg szükséges (Beállítások → Rögzítés)" : "FFmpeg required (Settings → Capture)";
    }}
  }} catch {{}}
}}

let lsReconnectTimer = 0;
let lsWatchdogTimer = 0;
let lsDiagTimer = 0;
let lsRecoveries = 0;
let lsReconnectAttempt = 0;
let lsBytesWindow = 0;
let lsLastBytesTs = 0;
let lsLastFrames = 0;
let lsLastFramesTs = 0;
let lsLastFrameChangeMs = 0;
let lsLastVideoTime = -1;
let lsSoftHealTried = false;
let lsLastPingMs = null;
let lsLastBufMs = 0;
let lsLastNetMbps = 0;
let lsLastFps = 0;
let lsDiagHistory = [];
let lsGameFps = 0;
let lsGameRunning = false;
let lsLowFpsStreak = 0;

function clearStreamLowFpsWarning() {{
  lsLowFpsStreak = 0;
  document.getElementById("ls-lowfps-banner")?.classList.remove("show");
  const pill = document.getElementById("ls-fps-warn-pill");
  if (pill) pill.style.display = "none";
  const dot = document.getElementById("ls-dot");
  if (dot) {{
    dot.classList.remove("warn-dot");
    dot.textContent = "";
    dot.title = "";
  }}
}}

function evaluateStreamLowFpsWarning() {{
  const banner = document.getElementById("ls-lowfps-banner");
  const txt = document.getElementById("ls-lowfps-text");
  const pill = document.getElementById("ls-fps-warn-pill");
  const dot = document.getElementById("ls-dot");
  if (!lsStreaming) {{
    clearStreamLowFpsWarning();
    return;
  }}
  const targetFps = Math.max(24, Number(lsConfig.fps) || 60);
  // Trigger strictly below 60 FPS (or below requested target FPS when 30/60/120 is set!)
  const warnLimit = targetFps >= 60 ? targetFps : targetFps;
  let measuredFps = 0;
  let below = false;

  if (lsGameRunning && lsGameFps > 0) {{
    measuredFps = Math.round(lsGameFps);
    below = measuredFps < 60 || measuredFps < warnLimit;
  }} else if (lsLastFps > 0) {{
    measuredFps = Math.round(lsLastFps);
    below = measuredFps < warnLimit || (targetFps >= 60 && measuredFps < 60);
  }}

  if (below) {{
    lsLowFpsStreak++;
  }} else {{
    lsLowFpsStreak = 0;
  }}

  if (lsLowFpsStreak >= 2) {{
    if (dot) {{
      dot.classList.add("warn-dot");
      dot.textContent = "!";
      dot.title = IS_HU
        ? `Alacsony FPS (${{measuredFps}} FPS) — a streamelés teljesítménye csökkenhet és akadhat`
        : `Low FPS (${{measuredFps}} FPS) — streaming performance may degrade and stutter`;
    }}
    if (txt) {{
      txt.innerHTML = IS_HU
        ? `<strong>Teljesítményprobléma (${{measuredFps}} FPS / cél: ${{targetFps}} FPS):</strong> a streamelés teljesítménye csökkenhet, a közvetítés akadozhat. A játék grafikai beállításainak csökkentése segíthet ezen az állapoton.`
        : `<strong>Performance Warning (${{measuredFps}} FPS / target: ${{targetFps}} FPS):</strong> streaming performance may degrade and playback may stutter. Lowering the game's graphics settings can help improve smoothness.`;
    }}
    banner?.classList.add("show");
    if (pill) {{
      pill.style.display = "inline-flex";
      pill.textContent = IS_HU
        ? `! ${{measuredFps}} FPS — Akadozhat`
        : `! ${{measuredFps}} FPS — May stutter`;
    }}
  }} else {{
    banner?.classList.remove("show");
    if (pill) pill.style.display = "none";
    if (dot) {{
      dot.classList.remove("warn-dot");
      dot.textContent = "";
      dot.title = "";
    }}
  }}
}}

function showStreamLoader(show, icon, title, sub) {{
  const el = document.getElementById("ls-stage-loader");
  if (!el) return;
  if (show) {{
    if (icon) document.getElementById("ls-loader-icon").textContent = icon;
    if (title) document.getElementById("ls-loader-title").textContent = title;
    if (sub) document.getElementById("ls-loader-sub").textContent = sub;
    el.classList.add("show");
  }} else {{
    el.classList.remove("show");
  }}
}}

function drawStreamDiagChart() {{
  const cv = document.getElementById("ls-diag-cv");
  if (!cv || activeTab !== "stream") return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = cv.clientWidth || 720, h = cv.clientHeight || 112;
  if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {{
    cv.width = Math.round(w * dpr); cv.height = Math.round(h * dpr);
  }}
  const ctx = cv.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  const padL = 8, padR = 8, padT = 10, padB = 10;
  const pw = w - padL - padR, ph = h - padT - padB;
  ctx.strokeStyle = "rgba(148,197,255,0.08)";
  ctx.lineWidth = 1;
  for (let i = 0; i <= 3; i++) {{
    const y = padT + (ph * i) / 3;
    ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(w - padR, y); ctx.stroke();
  }}

  if (lsDiagHistory.length < 2) {{
    ctx.fillStyle = "rgba(148,163,184,0.5)";
    ctx.font = "600 11px Inter,sans-serif";
    ctx.textAlign = "center";
    ctx.fillText(IS_HU ? "Stream diagnosztika elindul a közvetítéssel" : "Stream diagnostics starts when live", w / 2, h / 2 + 4);
    return;
  }}

  const n = lsDiagHistory.length;
  const maxLat = Math.max(120, ...lsDiagHistory.map(p => Math.max(p.lat || 0, p.ping || 0)));
  const maxNet = Math.max(20, ...lsDiagHistory.map(p => p.net || 0));
  const maxFps = Math.max(60, lsConfig.fps || 60, ...lsDiagHistory.map(p => p.fps || 0));

  const plot = (key, maxV, color, width = 2) => {{
    ctx.beginPath();
    let started = false;
    for (let i = 0; i < n; i++) {{
      const v = lsDiagHistory[i][key];
      if (v == null) continue;
      const x = padL + (i / Math.max(1, n - 1)) * pw;
      const y = padT + ph * (1 - Math.min(1, Math.max(0, v / maxV)));
      if (!started) {{ ctx.moveTo(x, y); started = true; }} else ctx.lineTo(x, y);
    }}
    if (!started) return;
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.lineJoin = "round";
    ctx.stroke();
  }};
  plot("net", maxNet, "#a78bfa", 1.7);
  plot("fps", maxFps, "#fbbf24", 1.9);
  plot("ping", maxLat, "#38bdf8", 1.8);
  plot("lat", maxLat, "#34d399", 2.2);
}}

function startStreamDiagnosticsLoop(vid) {{
  clearInterval(lsDiagTimer);
  clearInterval(lsWatchdogTimer);
  lsLastBytesTs = performance.now();
  lsLastFramesTs = performance.now();
  lsLastFrameChangeMs = performance.now();
  lsLastFrames = 0;
  lsLastVideoTime = -1;
  lsSoftHealTried = false;

  // 1s LAN Ping + Network Mbps + Stream FPS + Real WebRTC getStats() updater
  lsDiagTimer = setInterval(async () => {{
    if (!lsStreaming) return;
    const now = performance.now();
    let dropped = 0;

    if (lsTransport === "webrtc" && lsPc) {{
      try {{
        const stats = await lsPc.getStats();
        let bytesRx = 0, jbDelay = 0, jbEmitted = 0, fpsStat = 0, rttMs = null;
        stats.forEach(rep => {{
          if (rep.type === "inbound-rtp" && rep.kind === "video") {{
            bytesRx = rep.bytesReceived || 0;
            fpsStat = Math.round(rep.framesPerSecond || 0);
            dropped = rep.framesDropped || 0;
            jbDelay = rep.jitterBufferDelay || 0;
            jbEmitted = rep.jitterBufferEmittedCount || 0;
          }}
          if (rep.type === "candidate-pair" && rep.state === "succeeded" && rep.currentRoundTripTime != null) {{
            rttMs = Math.max(1, Math.round(rep.currentRoundTripTime * 1000));
          }}
        }});
        const dtB = Math.max(0.2, (now - lsLastBytesTs) / 1000);
        const dBytes = Math.max(0, bytesRx - lsPrevRtcBytes);
        lsPrevRtcBytes = bytesRx;
        lsLastBytesTs = now;
        lsLastNetMbps = Math.round(((dBytes * 8) / dtB / 1_000_000) * 10) / 10;
        const dEmit = jbEmitted - lsPrevRtcJbEmitted;
        if (dEmit > 0) {{
          lsLastBufMs = Math.max(1, Math.round(((jbDelay - lsPrevRtcJbDelay) / dEmit) * 1000));
        }}
        lsPrevRtcJbDelay = jbDelay;
        lsPrevRtcJbEmitted = jbEmitted;
        lsLastFps = fpsStat;
        if (rttMs != null) lsLastPingMs = rttMs;
        const latPill = document.getElementById("ls-lat-pill");
        if (latPill) {{
          latPill.style.display = "inline-flex";
          const totMs = lsLastBufMs + (lsLastPingMs || 0);
          latPill.textContent = `⚡ ${{totMs}}ms • WebRTC UDP`;
          latPill.className = totMs <= 45 ? "pill seed" : totMs <= 95 ? "pill dl" : "pill pause";
        }}
      }} catch {{}}
    }} else {{
      try {{
        const t0 = performance.now();
        const pr = await fetch("/api/ping?t=" + Date.now(), {{ cache: "no-store" }});
        if (pr.ok) lsLastPingMs = Math.max(1, Math.round(performance.now() - t0));
      }} catch {{ lsLastPingMs = null; }}

      const dtB = Math.max(0.2, (now - lsLastBytesTs) / 1000);
      lsLastNetMbps = Math.round(((lsBytesWindow * 8) / dtB / 1_000_000) * 10) / 10;
      lsBytesWindow = 0;
      lsLastBytesTs = now;

      if (vid.getVideoPlaybackQuality) {{
        const q = vid.getVideoPlaybackQuality();
        const dtF = Math.max(0.2, (now - lsLastFramesTs) / 1000);
        const df = Math.max(0, (q.totalVideoFrames || 0) - lsLastFrames);
        lsLastFps = Math.round(df / dtF);
        lsLastFrames = q.totalVideoFrames || 0;
        lsLastFramesTs = now;
        dropped = q.droppedVideoFrames || 0;
      }}
    }}

    const setT = (id, v) => {{ const e = document.getElementById(id); if (e) e.textContent = v; }};
    setT("lsd-lat", lsLastBufMs + " ms");
    setT("lsd-ping", lsLastPingMs != null ? lsLastPingMs + " ms" : "—");
    setT("lsd-net", lsLastNetMbps.toFixed(1) + " Mbit/s");
    setT("lsd-fps", lsLastFps + " FPS");
    setT("lsd-drop", String(dropped));
    setT("lsd-heal", String(lsRecoveries));
    if (vid.videoWidth && vid.videoHeight) {{
      setT("lsd-res-lbl", `${{vid.videoWidth}}×${{vid.videoHeight}} • ${{lsTransport === "webrtc" ? "WebRTC UDP H264" : (lsConfig.codec?.toUpperCase() || "H264") + " MSE"}} • ${{lsConfig.fps || 60}}Hz`);
    }}

    lsDiagHistory.push({{ lat: lsLastBufMs, ping: lsLastPingMs, net: lsLastNetMbps, fps: lsLastFps }});
    if (lsDiagHistory.length > 60) lsDiagHistory.shift();
    drawStreamDiagChart();

    // Lightweight (<0.05ms) live game FPS check -> warn if game FPS drops below requested stream FPS!
    try {{
      const fr = await fetch("/api/stream/fps?t=" + Date.now(), {{ cache: "no-store" }});
      if (fr.ok) {{
        const fj = await fr.json();
        lsGameRunning = Boolean(fj.running);
        lsGameFps = Number(fj.fps) || 0;
      }}
    }} catch {{}}
    evaluateStreamLowFpsWarning();
  }}, 1000);

  // 500ms SELF-HEALING FREEZE WATCHDOG!
  lsWatchdogTimer = setInterval(() => {{
    if (!lsStreaming) return;
    const now = performance.now();
    const curT = vid.currentTime || 0;
    const qFrames = vid.getVideoPlaybackQuality ? (vid.getVideoPlaybackQuality().totalVideoFrames || 0) : 0;

    if (curT !== lsLastVideoTime || qFrames > lsLastFrames) {{
      lsLastVideoTime = curT;
      lsLastFrameChangeMs = now;
      lsSoftHealTried = false;
      if (vid.videoWidth > 0) showStreamLoader(false);
    }}

    if (lsTransport === "webrtc") {{
      const frozenMs = now - lsLastFrameChangeMs;
      if (frozenMs > 5500) {{
        triggerStreamSelfHeal(IS_HU ? "WebRTC képkocka megállt — újracsatlakozás..." : "WebRTC video stalled — reconnecting...");
      }}
      return;
    }}

    // Fix #1: currentTime fell behind evicted buffered.start(0) -> instant jump to live edge!
    try {{
      if (vid.buffered.length) {{
        const bStart = vid.buffered.start(0);
        const bEnd = vid.buffered.end(vid.buffered.length - 1);
        if (curT < bStart - 0.02) {{
          vid.currentTime = Math.max(bStart, bEnd - 0.05);
          vid.play().catch(() => {{}});
          return;
        }}
      }}
    }} catch {{}}

    const frozenMs = now - lsLastFrameChangeMs;
    if (frozenMs > 2200 && !lsSoftHealTried && vid.buffered.length) {{
      // Soft self-heal: jump to live edge & nudge playback!
      lsSoftHealTried = true;
      try {{
        const bEnd = vid.buffered.end(vid.buffered.length - 1);
        vid.currentTime = Math.max(0, bEnd - 0.04);
        vid.play().catch(() => {{}});
      }} catch {{}}
    }} else if (frozenMs > 4600) {{
      // Hard self-heal: stream genuinely froze -> trigger automatic reconnect!
      triggerStreamSelfHeal(IS_HU ? "Képkocka megállt — automatikus újracsatlakozás..." : "Stream froze — auto-reconnecting...");
    }}
  }}, 500);
}}

function triggerStreamSelfHeal(reason) {{
  if (!lsStreaming) return;
  clearTimeout(lsReconnectTimer);
  clearInterval(lsWatchdogTimer);
  clearInterval(lsDiagTimer);
  if (lsAbort) {{ try {{ lsAbort.abort(); }} catch {{}} lsAbort = null; }}
  if (lsDataChannel) {{ try {{ lsDataChannel.close(); }} catch {{}} lsDataChannel = null; }}
  if (lsPc) {{ try {{ lsPc.close(); }} catch {{}} lsPc = null; }}
  lsRecoveries++;
  lsReconnectAttempt++;
  const delayMs = Math.min(3500, 900 + lsReconnectAttempt * 600);
  const stPill = document.getElementById("ls-status-pill");
  if (stPill) stPill.textContent = IS_HU ? `↻ Öngyógyítás (#${{lsReconnectAttempt}})...` : `↻ Healing (#${{lsReconnectAttempt}})...`;
  const hEl = document.getElementById("lsd-heal");
  if (hEl) hEl.textContent = String(lsRecoveries);
  showStreamLoader(
    true,
    "🔄",
    IS_HU ? "Kapcsolat megszakadt" : "Connection Interrupted",
    `${{reason}} (${{IS_HU ? "próbálkozás" : "attempt"}} #${{lsReconnectAttempt}})`
  );
  lsReconnectTimer = setTimeout(() => {{
    if (lsStreaming) startLiveStream(true);
  }}, delayMs);
}}

function startLatencySupervisor(vid) {{
  cancelAnimationFrame(lsLatRaf);
  const latPill = document.getElementById("ls-lat-pill");
  if (latPill) latPill.style.display = "inline-flex";
  const tick = () => {{
    if (!lsStreaming) return;
    lsLatRaf = requestAnimationFrame(tick);
    try {{
      if (vid.buffered.length) {{
        const start = vid.buffered.start(0);
        const end = vid.buffered.end(vid.buffered.length - 1);
        if (vid.currentTime < start) {{
          vid.currentTime = Math.max(start, end - 0.025);
        }}
        const lag = Math.max(0, end - vid.currentTime);
        lsLastBufMs = Math.round(lag * 1000);
        // Butter-smooth steady 1.0x pacing (avoid playbackRate jitter below 220ms; snap immediately above 450ms!)
        if (lag > 0.45) {{
          vid.currentTime = Math.max(start, end - 0.025);
          vid.playbackRate = 1.0;
        }} else if (lag > 0.22) {{
          vid.playbackRate = 1.04;
        }} else if (vid.playbackRate !== 1.0) {{
          vid.playbackRate = 1.0;
        }}
        if (latPill) {{
          latPill.textContent = `⚡ ${{lsLastBufMs}}ms`;
          latPill.className = lsLastBufMs <= 90 ? "pill seed" : lsLastBufMs <= 200 ? "pill dl" : "pill pause";
        }}
      }}
    }} catch {{}}
  }};
  lsLatRaf = requestAnimationFrame(tick);
}}

async function startWebRtcStream(vid, stPill) {{
  const pc = new RTCPeerConnection({{ iceServers: [] }});
  lsPc = pc;
  lsTransport = "webrtc";
  lsPrevRtcBytes = 0;
  lsPrevRtcJbDelay = 0;
  lsPrevRtcJbEmitted = 0;

  // Unordered zero-retransmit UDP DataChannel = <1ms Mouse/Keyboard/Gamepad input!
  lsDataChannel = pc.createDataChannel("input", {{ ordered: false, maxRetransmits: 0 }});
  pc.addTransceiver("video", {{ direction: "recvonly" }});

  pc.ontrack = (ev) => {{
    if (!lsStreaming || lsPc !== pc) return;
    try {{
      if (ev.receiver) {{
        // 1-frame (16ms) smooth VSync jitter cushion absorbs tiny LAN/Wi-Fi arrival jitter
        // cleanly without micro-stuttering while staying ~30ms glass-to-glass!
        if ("playoutDelayHint" in ev.receiver) ev.receiver.playoutDelayHint = 0.016;
        if ("jitterBufferTarget" in ev.receiver) ev.receiver.jitterBufferTarget = 16;
      }}
    }} catch {{}}
    const stream = (ev.streams && ev.streams[0]) ? ev.streams[0] : new MediaStream([ev.track]);
    vid.srcObject = stream;
    vid.play().catch(() => {{}});
  }};

  let discTimer = 0;
  pc.onconnectionstatechange = () => {{
    if (!lsStreaming || lsPc !== pc) return;
    const st = pc.connectionState;
    if (st === "connected") {{
      clearTimeout(discTimer);
      lsReconnectAttempt = 0;
    }} else if (st === "failed" || st === "closed") {{
      clearTimeout(discTimer);
      triggerStreamSelfHeal(IS_HU ? "WebRTC UDP kapcsolat megszakadt" : "WebRTC UDP connection lost");
    }} else if (st === "disconnected") {{
      clearTimeout(discTimer);
      discTimer = setTimeout(() => {{
        if (lsStreaming && lsPc === pc && pc.connectionState !== "connected") {{
          triggerStreamSelfHeal(IS_HU ? "WebRTC jel elveszett" : "WebRTC signal interrupted");
        }}
      }}, 2600);
    }}
  }};

  const offer = await pc.createOffer();
  await pc.setLocalDescription(offer);
  // Wait briefly for local LAN host ICE candidates (typically <30ms, capped at 500ms)
  await new Promise(resolve => {{
    if (pc.iceGatheringState === "complete") return resolve();
    const t = setTimeout(resolve, 500);
    pc.addEventListener("icegatheringstatechange", () => {{
      if (pc.iceGatheringState === "complete") {{ clearTimeout(t); resolve(); }}
    }});
  }});

  const resp = await fetch("/api/stream/webrtc", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify({{ sdp: pc.localDescription.sdp, type: "offer" }}),
    signal: lsAbort.signal,
  }});
  if (!resp.ok) {{
    const j = await resp.json().catch(() => ({{}}));
    throw new Error(j.error || `HTTP ${{resp.status}}`);
  }}
  const ans = await resp.json();
  if (!lsStreaming || lsPc !== pc) return;
  await pc.setRemoteDescription({{ type: "answer", sdp: ans.sdp }});

  const encName = ans.encoder || "h264";
  const capName = ans.capture || "";
  const capNice = capName === "ddagrab_gpu_scale" ? "GPU VRAM Scale" : capName === "ddagrab_gpu_nv12" || capName === "ddagrab_gpu" ? "GPU Zero-Copy" : capName === "ddagrab_sw" ? "CPU Scale" : capName;
  const encEl = document.getElementById("lsd-enc");
  if (encEl) encEl.textContent = `WebRTC UDP • ${{encName}}${{capNice ? " • " + capNice : ""}}`;
  stPill.textContent = `⚡ WebRTC • ${{encName}}${{lsConfig.audioEnabled !== false ? " + 🔊" : ""}}`;
  startStreamDiagnosticsLoop(vid);
}}

async function startLiveStream(isReconnect = false) {{
  clearTimeout(lsReconnectTimer);
  if (!isReconnect) {{
    lsReconnectAttempt = 0;
    lsDiagHistory = [];
  }}
  stopLiveStream(false, true);
  lsStreaming = true;
  document.getElementById("ls-stage")?.classList.add("live-playing");
  syncStreamCursorClass();
  const vid = document.getElementById("ls-video");
  const ph = document.getElementById("ls-placeholder");
  const stPill = document.getElementById("ls-status-pill");
  document.getElementById("ls-start-btn")?.classList.add("hidden");
  document.getElementById("ls-stop-btn")?.classList.remove("hidden");
  if (ph) ph.style.display = "none";
  stPill.textContent = isReconnect
    ? (IS_HU ? `↻ Újracsatlakozás (#${{lsReconnectAttempt}})...` : `↻ Reconnecting (#${{lsReconnectAttempt}})...`)
    : (IS_HU ? "Csatlakozás..." : "Connecting...");
  showStreamLoader(
    true,
    isReconnect ? "🔄" : "⚡",
    isReconnect ? (IS_HU ? "Kapcsolat helyreállítása..." : "Reconnecting Stream...") : (IS_HU ? "Zero-Delay WebRTC indítása..." : "Starting Zero-Delay WebRTC..."),
    IS_HU ? "WebRTC UDP H.264 videó + <1ms UDP vezérlés + WASAPI hang csatlakoztatása..." : "Connecting WebRTC UDP H.264 video + <1ms UDP input + WASAPI audio..."
  );
  // Video element is pure video (muted for guaranteed instant autoplay); audio runs independently via 25ms Web Audio PCM!
  vid.muted = true;

  const isHevc = (lsConfig.codec || "h264") === "h265";
  lsAbort = new AbortController();

  // Launch independent 25ms Web Audio WASAPI stream in parallel (never blocks or stalls video!)
  startLiveAudio();

  // PRIMARY TRANSPORT: Native Zero-Delay WebRTC UDP RTP H.264 (automatically used for H.264!)
  if (!isHevc && typeof RTCPeerConnection !== "undefined") {{
    try {{
      await startWebRtcStream(vid, stPill);
      startRemoteGamepadLoop();
      document.getElementById("ls-stage")?.focus({{ preventScroll: true }});
      return;
    }} catch (rtcErr) {{
      if (!lsStreaming || rtcErr?.name === "AbortError") return;
      if (lsDataChannel) {{ try {{ lsDataChannel.close(); }} catch {{}} lsDataChannel = null; }}
      if (lsPc) {{ try {{ lsPc.close(); }} catch {{}} lsPc = null; }}
      console.warn("WebRTC fallback to MSE:", rtcErr);
    }}
  }}

  lsTransport = "mse";
  const streamUrl = `/api/stream/live.mp4?t=${{Date.now()}}`;

  try {{
    const resp = await fetch(streamUrl, {{ signal: lsAbort.signal }});
    if (!resp.ok || !resp.body) {{
      const detail = await resp.text().catch(() => "");
      throw new Error(`HTTP ${{resp.status}}${{detail ? ": " + detail.slice(0, 140) : ""}}`);
    }}
    const encName = resp.headers.get("x-stream-encoder") || (lsConfig.codec || "h264");
    const capName = resp.headers.get("x-stream-capture") || "";
    const encEl = document.getElementById("lsd-enc");
    if (encEl) encEl.textContent = `${{encName}}${{capName ? " • " + capName.replace("ddagrab_", "DDA ") : ""}}`;

    const mimeCandidates = isHevc
      ? ['video/mp4; codecs="hvc1.1.6.L150.90"', 'video/mp4; codecs="hvc1.1.6.L120.90"', 'video/mp4; codecs="hev1.1.6.L120.90"']
      : ['video/mp4; codecs="avc1.4D4032"', 'video/mp4; codecs="avc1.640032"', 'video/mp4; codecs="avc1.4D4028"', 'video/mp4; codecs="avc1.42E028"'];
    const mseMime = window.MediaSource ? mimeCandidates.find(m => MediaSource.isTypeSupported(m)) : null;

    if (!mseMime) {{
      try {{ lsAbort.abort(); }} catch {{}}
      vid.src = streamUrl;
      vid.play().catch(() => {{}});
      startLatencySupervisor(vid);
      startStreamDiagnosticsLoop(vid);
      stPill.textContent = `● ${{encName}}${{lsConfig.audioEnabled !== false ? " + 🔊" : ""}}`;
      startRemoteGamepadLoop();
      return;
    }}

    const ms = new MediaSource();
    vid.src = URL.createObjectURL(ms);
    vid.onerror = () => {{
      if (lsStreaming) triggerStreamSelfHeal(IS_HU ? "Videó dekóder hiba" : "Video decoder error");
    }};
    ms.addEventListener("sourceopen", async () => {{
      try {{
        const sb = ms.addSourceBuffer(mseMime);
        sb.mode = "segments";
        const queue = [];
        let appending = false;
        let jumpedLive = false;

        const pump = () => {{
          if (appending || sb.updating || !queue.length || ms.readyState !== "open") return;
          try {{
            if (vid.buffered.length) {{
              const start = vid.buffered.start(0);
              const end = vid.buffered.end(vid.buffered.length - 1);
              if (end - start > 12 && vid.currentTime - start > 5) {{
                appending = true;
                sb.remove(start, Math.max(start, vid.currentTime - 3.5));
                return;
              }}
            }}
          }} catch {{}}
          let chunk;
          if (queue.length === 1) {{
            chunk = queue.shift();
          }} else {{
            let total = 0;
            for (const c of queue) total += c.byteLength;
            chunk = new Uint8Array(total);
            let off = 0;
            while (queue.length) {{
              const c = queue.shift();
              chunk.set(c, off);
              off += c.byteLength;
            }}
          }}
          try {{
            appending = true;
            sb.appendBuffer(chunk);
          }} catch (err) {{
            appending = false;
            if (err?.name === "QuotaExceededError" && vid.buffered.length) {{
              try {{
                queue.unshift(chunk);
                appending = true;
                sb.remove(vid.buffered.start(0), Math.max(vid.buffered.start(0), vid.currentTime - 0.5));
              }} catch {{
                appending = false;
                triggerStreamSelfHeal(IS_HU ? "Puffer megtelt" : "Buffer quota full");
              }}
            }} else {{
              triggerStreamSelfHeal(IS_HU ? "Stream dekóder újraindítás" : "Stream decoder reset");
            }}
          }}
        }};

        sb.addEventListener("updateend", () => {{
          appending = false;
          if (vid.buffered.length && lsStreaming) {{
            if (!jumpedLive) {{
              jumpedLive = true;
              try {{ vid.currentTime = Math.max(0, vid.buffered.end(vid.buffered.length - 1) - 0.015); }} catch {{}}
            }}
            if (vid.paused) vid.play().catch(() => {{}});
          }}
          pump();
        }});

        stPill.textContent = `● ${{encName}}${{lsConfig.audioEnabled !== false ? " + 🔊" : ""}}`;
        lsReconnectAttempt = 0;
        startLatencySupervisor(vid);
        startStreamDiagnosticsLoop(vid);
        const reader = resp.body.getReader();
        while (lsStreaming) {{
          const {{ value, done }} = await reader.read();
          if (done) {{
            if (lsStreaming) triggerStreamSelfHeal(IS_HU ? "A szerver lezárta a streamet" : "Stream closed by host");
            break;
          }}
          if (value && value.byteLength) {{
            lsBytesWindow += value.byteLength;
            queue.push(value);
            pump();
          }}
        }}
      }} catch (e) {{
        if (lsStreaming && e?.name !== "AbortError") {{
          triggerStreamSelfHeal(String(e?.message || e));
        }}
      }}
    }}, {{ once: true }});
  }} catch (e) {{
    if (lsStreaming && e?.name !== "AbortError") {{
      triggerStreamSelfHeal(String(e?.message || e));
      return;
    }}
  }}
  startRemoteGamepadLoop();
  document.getElementById("ls-stage")?.focus({{ preventScroll: true }});
}}

function stopLiveStream(callApi = true, keepPlaceholderHidden = false) {{
  lsStreaming = false;
  clearStreamLowFpsWarning();
  const lsStageEl = document.getElementById("ls-stage");
  lsStageEl?.classList.remove("live-playing");
  lsStageEl?.classList.remove("hide-cursor");
  stopLiveAudio();
  clearTimeout(lsReconnectTimer);
  clearInterval(lsWatchdogTimer);
  clearInterval(lsDiagTimer);
  cancelAnimationFrame(lsLatRaf);
  cancelAnimationFrame(kbmFlushRaf);
  kbmFlushRaf = 0;
  if (document.pointerLockElement) document.exitPointerLock?.();
  if (lsAbort) {{ try {{ lsAbort.abort(); }} catch {{}} lsAbort = null; }}
  if (lsDataChannel) {{ try {{ lsDataChannel.close(); }} catch {{}} lsDataChannel = null; }}
  if (lsPc) {{ try {{ lsPc.close(); }} catch {{}} lsPc = null; }}
  stopRemoteGamepadLoop();
  const vid = document.getElementById("ls-video");
  if (vid) {{ vid.onerror = null; vid.pause(); vid.srcObject = null; vid.removeAttribute("src"); vid.load(); }}
  if (!keepPlaceholderHidden) {{
    showStreamLoader(false);
    const ph = document.getElementById("ls-placeholder");
    if (ph) ph.style.display = "block";
    const latPill = document.getElementById("ls-lat-pill");
    if (latPill) latPill.style.display = "none";
    document.getElementById("ls-start-btn")?.classList.remove("hidden");
    document.getElementById("ls-stop-btn")?.classList.add("hidden");
    const stPill = document.getElementById("ls-status-pill");
    if (stPill) stPill.textContent = IS_HU ? "Készen áll" : "Ready";
  }}
  if (callApi) fetch("/api/stream/stop", {{ method: "POST" }}).catch(() => {{}});
}}

document.getElementById("ls-start-btn")?.addEventListener("click", () => startLiveStream(false));
document.getElementById("ls-stop-btn")?.addEventListener("click", () => stopLiveStream(true));
document.getElementById("ls-fs-btn")?.addEventListener("click", () => {{
  const st = document.getElementById("ls-stage");
  if (document.fullscreenElement) document.exitFullscreen(); else st?.requestFullscreen?.();
}});
document.getElementById("ls-mode")?.addEventListener("change", e => {{
  if (e.target.value === "source") document.getElementById("ls-res").value = "source";
  else if (document.getElementById("ls-res").value === "source") document.getElementById("ls-res").value = "1080p";
}});
document.getElementById("ls-res")?.addEventListener("change", e => {{
  const modeEl = document.getElementById("ls-mode");
  if (modeEl) modeEl.value = e.target.value === "source" ? "source" : "transcode";
}});
document.getElementById("ls-apply-btn")?.addEventListener("click", async () => {{
  const chosenRes = document.getElementById("ls-res").value;
  const chosenMode = chosenRes === "source" ? "source" : "transcode";
  const modeEl = document.getElementById("ls-mode");
  if (modeEl) modeEl.value = chosenMode;
  const payload = {{
    encoder: document.getElementById("ls-encoder").value,
    scaler: document.getElementById("ls-scaler")?.value || "auto",
    preset: document.getElementById("ls-preset").value,
    tune: document.getElementById("ls-tune").value,
    rateControl: document.getElementById("ls-rc").value,
    keyframeSec: Number(document.getElementById("ls-kf")?.value || 1),
    cpuThreads: Number(document.getElementById("ls-threads")?.value ?? 4),
    mode: chosenMode,
    codec: document.getElementById("ls-codec").value,
    resolution: chosenRes,
    fps: Number(document.getElementById("ls-fps").value),
    bitrateMbps: Number(document.getElementById("ls-bitrate").value),
    audioEnabled: document.getElementById("ls-audio-en").checked,
    audioBitrateKbps: Number(document.getElementById("ls-audio-br").value),
    allowGamepad: document.getElementById("ls-allow-gp").checked,
    showCursor: Boolean(document.getElementById("ls-show-cursor")?.checked),
  }};
  const r = await fetch("/api/stream/config", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify(payload),
  }});
  if (r.ok) {{
    lsConfig = await r.json();
    syncStreamCursorClass();
    syncStreamCaptureControls();
    showToast(IS_HU ? "Stream beállítások mentve!" : "Stream settings saved!");
    if (lsStreaming) startLiveStream();
  }} else {{
    showToast(IS_HU ? "Stream beállítás sikertelen" : "Failed to update stream settings");
  }}
}});

async function tapRemoteBtn(btnName) {{
  if (!lsConfig.allowGamepad) {{ showToast(IS_HU ? "Távoli kontroller letiltva" : "Remote gamepad disabled"); return; }}
  const base = {{ t: "gp", connected: true, kind: "touch", lx: 0, ly: 0, rx: 0, ry: 0, l2: 0, r2: 0 }};
  const down = {{ ...base, [btnName]: true }};
  const sendGp = (obj) => {{
    const s = JSON.stringify(obj);
    if (lsDataChannel && lsDataChannel.readyState === "open") {{
      try {{ lsDataChannel.send(s); return; }} catch {{}}
    }}
    fetch("/api/stream/gamepad", {{ method: "POST", headers: {{ "Content-Type": "application/json" }}, body: s }}).catch(() => {{}});
  }};
  sendGp(down);
  setTimeout(() => sendGp(base), 70);
}}

function startRemoteGamepadLoop() {{
  cancelAnimationFrame(gpRafId);
  const poll = () => {{
    if (!lsStreaming && activeTab !== "stream") return;
    gpRafId = requestAnimationFrame(poll);
    if (!lsConfig.allowGamepad) return;
    const pads = navigator.getGamepads ? [...navigator.getGamepads()].filter(Boolean) : [];
    const pill = document.getElementById("ls-gp-pill");
    if (!pads.length) {{
      if (pill) {{ pill.textContent = IS_HU ? "🎮 Csatlakoztass Xbox / DualSense kontrollert" : "🎮 Connect Xbox / DualSense gamepad"; pill.className = "pill"; }}
      return;
    }}
    const gp = pads[0];
    const idLow = (gp.id || "").toLowerCase();
    const kind = idLow.includes("dualsense") || idLow.includes("054c") || idLow.includes("dualshock") ? "dualsense"
      : idLow.includes("xbox") || idLow.includes("xinput") || idLow.includes("045e") ? "xbox" : "gamepad";
    if (pill) {{
      pill.textContent = `🎮 ${{kind === "dualsense" ? "DualSense" : kind === "xbox" ? "Xbox / XInput" : "Gamepad"}} AKTÍV`;
      pill.className = "pill seed";
    }}
    const dz = v => (Math.abs(v || 0) < 0.08 ? 0 : Math.round(v * 50) / 50);
    const b = i => Boolean(gp.buttons[i]?.pressed);
    const bv = i => Math.round((gp.buttons[i]?.value || 0) * 50) / 50;
    const frame = {{
      t: "gp",
      connected: true,
      kind,
      lx: dz(gp.axes[0]), ly: dz(gp.axes[1]),
      rx: dz(gp.axes[2]), ry: dz(gp.axes[3]),
      l2: bv(6), r2: bv(7),
      south: b(0), east: b(1), west: b(2), north: b(3),
      l1: b(4), r1: b(5), select: b(8), start: b(9),
      l3: b(10), r3: b(11),
      up: b(12), down: b(13), left: b(14), right: b(15),
      home: b(16),
    }};
    const sig = JSON.stringify(frame);
    const now = performance.now();
    if (sig !== gpLastSig || now - gpLastSentMs > 250) {{
      if (lsDataChannel && lsDataChannel.readyState === "open") {{
        gpLastSig = sig;
        gpLastSentMs = now;
        try {{ lsDataChannel.send(sig); }} catch {{}}
      }} else if (!gpInFlight) {{
        gpLastSig = sig;
        gpLastSentMs = now;
        gpInFlight = true;
        fetch("/api/stream/gamepad", {{
          method: "POST",
          headers: {{ "Content-Type": "application/json" }},
          body: sig,
        }}).catch(() => {{}}).finally(() => {{ gpInFlight = false; }});
      }}
    }}
  }};
  gpRafId = requestAnimationFrame(poll);
}}
function stopRemoteGamepadLoop() {{
  cancelAnimationFrame(gpRafId);
  gpRafId = 0;
  gpLastSig = "";
}}
window.addEventListener("gamepadconnected", () => {{
  if (activeTab === "stream") showToast(IS_HU ? "Távoli kontroller csatlakoztatva!" : "Remote gamepad connected!");
}});

// === APPLE TV / MOONLIGHT ZERO-LATENCY HOST CONTROLS ===
function renderAppleTvStatus(st, cfg) {{
  const dot = document.getElementById("atv-dot");
  const pill = document.getElementById("atv-status-pill");
  const ipPill = document.getElementById("atv-ip-pill");
  const vigPill = document.getElementById("atv-vigem-pill");
  const instBtn = document.getElementById("atv-install-btn");
  const startBtn = document.getElementById("atv-start-btn");
  const stopBtn = document.getElementById("atv-stop-btn");
  const errBox = document.getElementById("atv-err-box");
  const clientsBox = document.getElementById("atv-clients-list");

  if (dot) {{
    dot.style.background = st.running ? "#34d399" : st.installing ? "#fbbf24" : "#64748b";
    dot.style.boxShadow = st.running ? "0 0 12px #34d399" : "none";
  }}
  if (pill) {{
    pill.className = st.running ? "pill seed" : st.installing ? "pill pause" : "pill";
    pill.textContent = st.running
      ? (IS_HU ? `● Fut (${{st.activeEncoder || "GPU"}})` : `● Running (${{st.activeEncoder || "GPU"}})`)
      : st.installing
        ? (IS_HU ? "⬇ Telepítés folyamatban..." : "⬇ Installing...")
        : st.installed
          ? (IS_HU ? "○ Leállítva (Kész)" : "○ Stopped (Ready)")
          : (IS_HU ? "○ Motor nincs telepítve" : "○ Engine Not Installed");
  }}
  if (ipPill && st.lanIp) {{
    ipPill.style.display = "inline-flex";
    ipPill.textContent = `LAN: ${{st.lanIp}}`;
  }}
  if (vigPill) {{
    vigPill.style.display = "inline-flex";
    vigPill.className = st.vigemInstalled ? "pill seed" : "pill pause";
    vigPill.textContent = st.vigemInstalled
      ? "🎮 ViGEmBus OK"
      : (IS_HU ? "⚠️ ViGEmBus ajánlott (Beállítások → Driverek)" : "⚠️ ViGEmBus recommended (Settings → Drivers)");
  }}
  instBtn?.classList.toggle("hidden", st.installed || st.installing);
  startBtn?.classList.toggle("hidden", st.running || st.installing);
  stopBtn?.classList.toggle("hidden", !st.running);

  if (errBox) {{
    if (st.lastError) {{
      errBox.textContent = "⚠️ " + st.lastError;
      errBox.classList.add("show");
    }} else {{
      errBox.classList.remove("show");
    }}
  }}
  if (clientsBox) {{
    const list = st.pairedClients || [];
    if (!list.length) {{
      clientsBox.innerHTML = `<span class="muted">${{st.running ? (IS_HU ? "Még nincs párosított Apple TV — nyisd meg a Moonlight appot az Apple TV-n és írd be fent a 4 jegyű PIN-t!" : "No paired Apple TV yet — open Moonlight on Apple TV and enter the 4-digit PIN above!") : (IS_HU ? "Indítsd el a Hostot a párosított eszközök megjelenítéséhez." : "Start the host to view and pair Apple TV devices.")}}</span>`;
    }} else {{
      clientsBox.innerHTML = list.map(c => `<div class="pill seed" style="padding:6px 12px;gap:8px;"><span>📺 ${{esc(c.name)}}</span><button class="btn danger" style="padding:2px 8px;font-size:.68rem;" onclick="unpairAppleTv('${{esc(c.uuid)}}')">✕</button></div>`).join("");
    }}
  }}
  if (cfg) {{
    const setV = (id, v) => {{ const e = document.getElementById(id); if (e) e.value = v; }};
    const setC = (id, v) => {{ const e = document.getElementById(id); if (e) e.checked = Boolean(v); }};
    setV("atv-host-name", cfg.hostName || "PrimeStation");
    setV("atv-capture", cfg.captureMethod || "auto");
    setV("atv-encoder", cfg.encoder || "auto");
    setV("atv-nv-preset", cfg.nvencPreset || "p1");
    setV("atv-nv-twopass", cfg.nvencTwopass || "quarter_res");
    setV("atv-amd-q", cfg.amdQuality || "speed");
    setV("atv-amd-rc", cfg.amdRc || "vbr_latency");
    setV("atv-qsv-preset", cfg.qsvPreset || "veryfast");
    setV("atv-sw-preset", cfg.swPreset || "superfast");
    setV("atv-threads", String(cfg.minThreads || 2));
    setV("atv-hevc", cfg.hevcMode || "auto");
    setV("atv-av1", cfg.av1Mode || "auto");
    setV("atv-max-br", String(cfg.maxBitrateMbps || 0));
    const qp = cfg.qp || 28;
    setV("atv-qp", String(qp));
    const ql = document.getElementById("atv-qp-lbl");
    if (ql) ql.textContent = String(qp);
    setV("atv-gamepad", cfg.gamepadMode || "x360");
    setV("atv-lan-enc", String(cfg.lanEncryptionMode ?? 0));
    const fec = cfg.fecPercentage || 20;
    setV("atv-fec", String(fec));
    const fl = document.getElementById("atv-fec-lbl");
    if (fl) fl.textContent = fec + "%";
    setV("atv-port", String(cfg.port || 47989));
    setV("atv-webui", cfg.webUiAccess || "pc");
    setV("atv-ping-to", String(cfg.pingTimeoutMs || 10000));
    setC("atv-autostart", cfg.autoStart);
    setC("atv-stream-audio", cfg.streamAudio !== false);
    setC("atv-ext-audio", cfg.externalAudio);
    setC("atv-dd-match", cfg.ddMatchDisplay);
    setC("atv-back-home", (cfg.backButtonTimeoutMs ?? 2000) > 0);
    setC("atv-nv-aq", cfg.nvencSpatialAq);
    setC("atv-nv-hags", cfg.nvencRealtimeHags !== false);
    setC("atv-upnp", cfg.upnp);
    syncAtvEncoderFields();
    const uiLink = document.getElementById("atv-sunshine-ui-link");
    if (uiLink && st.running && st.lanIp && cfg.webUiAccess === "lan") {{
      uiLink.href = `https://${{st.lanIp}}:${{(cfg.port || 47989) + 1}}`;
      uiLink.classList.remove("hidden");
    }} else if (uiLink) {{
      uiLink.classList.add("hidden");
    }}
  }}
}}

function syncAtvEncoderFields() {{
  const enc = document.getElementById("atv-encoder")?.value || "auto";
  const show = (cls, on) => document.querySelectorAll("." + cls).forEach(el => el.classList.toggle("hidden", !on));
  show("atv-enc-nv", enc === "auto" || enc === "nvenc");
  show("atv-enc-amd", enc === "amf");
  show("atv-enc-qsv", enc === "qsv");
  show("atv-enc-cpu", enc === "cpu");
}}

async function loadAppleTvStatus() {{
  try {{
    const r = await fetch("/api/appletv/status");
    if (!r.ok) return;
    const j = await r.json();
    renderAppleTvStatus(j.status || {{}}, j.settings || null);
  }} catch {{}}
}}

async function unpairAppleTv(uuid) {{
  const r = await fetch("/api/appletv/unpair", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify({{ uuid }}),
  }});
  const j = await r.json().catch(() => ({{}}));
  if (r.ok && j.status) {{
    renderAppleTvStatus(j.status, null);
    showToast(IS_HU ? "Eszköz leválasztva" : "Device unpaired");
  }} else showToast(j.error || "Unpair failed");
}}

document.getElementById("atv-refresh-btn")?.addEventListener("click", loadAppleTvStatus);
document.getElementById("atv-install-btn")?.addEventListener("click", async () => {{
  showToast(IS_HU ? "Apple TV motor letöltése és telepítése..." : "Downloading & installing Apple TV Host engine...");
  const r = await fetch("/api/appletv/install", {{ method: "POST" }});
  const j = await r.json().catch(() => ({{}}));
  if (r.ok && j.status) {{
    renderAppleTvStatus(j.status, null);
    showToast(IS_HU ? "Apple TV motor telepítve!" : "Apple TV Host engine installed!");
  }} else showToast(j.error || "Install failed");
}});
document.getElementById("atv-start-btn")?.addEventListener("click", async () => {{
  showToast(IS_HU ? "Apple TV Host indítása..." : "Starting Apple TV Host...");
  const r = await fetch("/api/appletv/start", {{ method: "POST" }});
  const j = await r.json().catch(() => ({{}}));
  if (r.ok && j.status) {{
    renderAppleTvStatus(j.status, null);
    showToast(IS_HU ? "Apple TV Host elindult! Nyisd meg a Moonlightot az Apple TV-n." : "Apple TV Host running! Open Moonlight on your Apple TV.");
  }} else showToast(j.error || "Start failed");
}});
document.getElementById("atv-stop-btn")?.addEventListener("click", async () => {{
  const r = await fetch("/api/appletv/stop", {{ method: "POST" }});
  const j = await r.json().catch(() => ({{}}));
  if (r.ok && j.status) {{
    renderAppleTvStatus(j.status, null);
    showToast(IS_HU ? "Apple TV Host leállítva" : "Apple TV Host stopped");
  }}
}});
document.getElementById("atv-pair-btn")?.addEventListener("click", async () => {{
  const pin = (document.getElementById("atv-pin-in")?.value || "").trim();
  const name = (document.getElementById("atv-name-in")?.value || "Apple TV").trim();
  const r = await fetch("/api/appletv/pair", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify({{ pin, name }}),
  }});
  const j = await r.json().catch(() => ({{}}));
  if (r.ok && j.status) {{
    document.getElementById("atv-pin-in").value = "";
    renderAppleTvStatus(j.status, null);
    showToast(IS_HU ? "Apple TV sikeresen párosítva!" : "Apple TV paired successfully!");
  }} else showToast(j.error || (IS_HU ? "Hibás vagy lejárt 4 jegyű PIN" : "Invalid or expired 4-digit PIN"));
}});
document.getElementById("atv-apply-btn")?.addEventListener("click", async () => {{
  const payload = {{
    hostName: document.getElementById("atv-host-name")?.value || "PrimeStation",
    captureMethod: document.getElementById("atv-capture")?.value || "auto",
    encoder: document.getElementById("atv-encoder")?.value || "auto",
    nvencPreset: document.getElementById("atv-nv-preset")?.value || "p1",
    nvencTwopass: document.getElementById("atv-nv-twopass")?.value || "quarter_res",
    nvencSpatialAq: Boolean(document.getElementById("atv-nv-aq")?.checked),
    nvencRealtimeHags: Boolean(document.getElementById("atv-nv-hags")?.checked),
    amdQuality: document.getElementById("atv-amd-q")?.value || "speed",
    amdRc: document.getElementById("atv-amd-rc")?.value || "vbr_latency",
    qsvPreset: document.getElementById("atv-qsv-preset")?.value || "veryfast",
    swPreset: document.getElementById("atv-sw-preset")?.value || "superfast",
    minThreads: Number(document.getElementById("atv-threads")?.value || 2),
    qp: Number(document.getElementById("atv-qp")?.value || 28),
    maxBitrateMbps: Number(document.getElementById("atv-max-br")?.value || 0),
    hevcMode: document.getElementById("atv-hevc")?.value || "auto",
    av1Mode: document.getElementById("atv-av1")?.value || "auto",
    streamAudio: Boolean(document.getElementById("atv-stream-audio")?.checked),
    externalAudio: Boolean(document.getElementById("atv-ext-audio")?.checked),
    ddMatchDisplay: Boolean(document.getElementById("atv-dd-match")?.checked),
    gamepadMode: document.getElementById("atv-gamepad")?.value || "x360",
    backButtonTimeoutMs: document.getElementById("atv-back-home")?.checked ? 2000 : -1,
    fecPercentage: Number(document.getElementById("atv-fec")?.value || 20),
    lanEncryptionMode: Number(document.getElementById("atv-lan-enc")?.value || 0),
    port: Number(document.getElementById("atv-port")?.value || 47989),
    webUiAccess: document.getElementById("atv-webui")?.value || "pc",
    pingTimeoutMs: Number(document.getElementById("atv-ping-to")?.value || 10000),
    autoStart: Boolean(document.getElementById("atv-autostart")?.checked),
    upnp: Boolean(document.getElementById("atv-upnp")?.checked),
  }};
  const r = await fetch("/api/appletv/config", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify(payload),
  }});
  const j = await r.json().catch(() => ({{}}));
  if (r.ok) {{
    renderAppleTvStatus(j.status || {{}}, j.settings || null);
    showToast(IS_HU ? "Sunshine / Apple TV beállítások mentve és alkalmazva!" : "Sunshine / Apple TV settings saved & applied!");
  }} else showToast(j.error || "Save failed");
}});

if (!document.getElementById("app-view").classList.contains("hidden")) {{
  try {{
    const savedTab = sessionStorage.getItem("ps_web_tab");
    if (savedTab) {{
      sessionStorage.removeItem("ps_web_tab");
      if (["diag", "library", "stream", "appletv", "torrents", "media"].includes(savedTab)) {{
        switchTab(savedTab);
      }}
    }}
  }} catch {{}}
  // Wait for ALL initial data (diagnostics + stream config + library + torrents/media) AND first chart paint
  // BEFORE fading out the preloader so the page appears 100% complete with zero late layout jumps!
  const bootTasks = [
    loadDiagnostics(true),
    loadLibrary(),
    ALLOW_S ? loadStreamConfig() : Promise.resolve(),
    ALLOW_T ? loadTorrents() : Promise.resolve(),
    ALLOW_M ? loadMedia() : Promise.resolve(),
  ];
  requestAnimationFrame(rtAnimLoop);
  Promise.race([
    Promise.allSettled(bootTasks),
    new Promise(res => setTimeout(res, 6500)),
  ]).then(() => {{
    requestAnimationFrame(() => requestAnimationFrame(hideBootPreloader));
  }});
  setInterval(() => {{ if (activeTab === "diag" && !lsStreaming) loadDiagnostics(false); }}, 1000);
  setInterval(() => {{ if (activeTab === "torrents" && ALLOW_T && !lsStreaming) loadTorrents(); }}, 4000);
  setInterval(() => {{ if (activeTab !== "diag" && !lsStreaming) loadDiagnostics(false); }}, 4000);
}} else {{
  requestAnimationFrame(() => setTimeout(hideBootPreloader, 180));
}}
</script>
</body>
</html>"##,
        lang = if is_hu { "hu" } else { "en" },
        lang_hu_cls = if is_hu { "active" } else { "" },
        lang_en_cls = if !is_hu { "active" } else { "" },
        default_user = default_user,
        login_cls = if authed { "hidden" } else { "" },
        app_cls = if authed { "" } else { "hidden" },
        login_sub = if is_hu {
            "Jelentkezz be a valós idejű diagnosztika, játékkönyvtár, élő közvetítés, PrimeTorrent és Médiatár távoli eléréséhez."
        } else {
            "Sign in to access live diagnostics, game library, live streaming, PrimeTorrent & your Media Gallery remotely."
        },
        no_pass_hint = if !has_password {
            format!(
                r#"<div class="muted" style="font-size:.74rem;text-align:center;">{}</div>"#,
                if is_hu {
                    "Tipp: nincs jelszó beállítva — kattints a Bejelentkezés gombra, vagy állíts be jelszót a PrimeStation Beállításokban."
                } else {
                    "Tip: no password set — click Sign In or configure a password in PrimeStation Settings."
                }
            )
        } else {
            String::new()
        },
        user_ph = if is_hu { "Felhasználónév" } else { "Username" },
        pass_ph = if is_hu { "Jelszó" } else { "Password" },
        login_btn = if is_hu { "Bejelentkezés" } else { "Sign In" },
        tab_diag_lbl = if is_hu { "Diagnosztika" } else { "Diagnostics" },
        tab_lib_lbl = if is_hu { "Könyvtár" } else { "Library" },
        tab_stream_lbl = if is_hu { "Élő közvetítés" } else { "Live Stream" },
        logout_lbl = if is_hu { "Kijelentkezés" } else { "Logout" },
        rt_title = if is_hu { "Valós idejű telemetria stúdió" } else { "Real-Time Telemetry Studio" },
        hw_cpu_lbl = if is_hu { "Processzor (CPU)" } else { "Processor (CPU)" },
        hw_gpu_lbl = if is_hu { "Videokártya (VGA)" } else { "Graphics (GPU)" },
        hw_ram_lbl = if is_hu { "Rendszermemória (RAM)" } else { "System Memory (RAM)" },
        hw_sys_lbl = if is_hu { "Rendszer & Kijelző" } else { "System & Display" },
        rt_temps = if is_hu { "Hőmérséklet & Teljesítmény (°C / W)" } else { "Temperatures & Power (°C / W)" },
        rt_usage = if is_hu { "Rendszerterhelés & Memória (%)" } else { "System Load & Memory (%)" },
        rt_clocks = if is_hu { "Processzor & GPU Órajelek (MHz)" } else { "CPU & GPU Frequencies (MHz)" },
        rt_fps = if is_hu { "Élő FPS, 1% / 0.1% Low & Frametime" } else { "Live FPS, 1% / 0.1% Low & Frametime" },
        core_title = if is_hu { "Magonkénti CPU Terhelés & Órajel" } else { "Per-Core CPU Load & Clock Matrix" },
        tab_stream = if allow_stream {
            format!(
                r#"<button class="btn" id="tab-stream">📡 {}</button>"#,
                if is_hu { "Élő" } else { "Live" }
            )
        } else {
            String::new()
        },
        tab_torrents = if allow_torrents {
            r#"<button class="btn" id="tab-torrents">⬇ PrimeTorrent</button>"#.to_string()
        } else {
            String::new()
        },
        tab_media = if allow_media {
            format!(
                r#"<button class="btn" id="tab-media">🎬 {}</button>"#,
                if is_hu { "Médiatár" } else { "Media" }
            )
        } else {
            String::new()
        },
        ls_ready_lbl = if is_hu { "Készen áll" } else { "Ready" },
        ls_gp_wait_lbl = if is_hu { "Nyomj gombot a kontrolleren" } else { "Press any gamepad button" },
        ls_start_lbl = if is_hu { "Élő kép indítása" } else { "Start Live Stream" },
        ls_stop_lbl = if is_hu { "Leállítás" } else { "Stop" },
        ls_ph_title = if is_hu { "PrimeStation Élő Közvetítés & Távoli Játék" } else { "PrimeStation Live Stream & Remote Play" },
        ls_ph_desc = if is_hu { "Kattints az Élő kép indítása gombra. Irányíthatod a PC-t billentyűzettel, egérrel (FPS Pointer Lock móddal is), vagy Xbox / DualSense kontrollerrel!" } else { "Click Start Live Stream. Control your PC directly with keyboard, mouse (including FPS Pointer Lock), or any Xbox / DualSense controller!" },
        ls_gp_hint = if is_hu { "Aktív: Billentyűzet + Egér (kattints a képre, FPS = Pointer Lock) + Xbox / DualSense kontroller" } else { "Active: Keyboard + Mouse (click stream, FPS = Pointer Lock) + Xbox / DualSense controller" },
        ls_cfg_title = if is_hu { "Stream beállítások (valós időben módosítható)" } else { "Live Stream Settings (Modifiable on the Fly)" },
        ls_cfg_sub = if is_hu { "Alkalmazáskor a PrimeStation menti és újracsatlakoztatja a közvetítést." } else { "Saves to PrimeStation settings and reconnects the live encoder seamlessly." },
        boot_loading_lbl = if is_hu { "Csatlakozás a PrimeStation konzolhoz..." } else { "Connecting to PrimeStation console..." },
        conn_lost_title = if is_hu { "Kapcsolat megszakadt" } else { "Connection Interrupted" },
        conn_lost_desc = if is_hu { "A kapcsolat megszakadt a PrimeStation PC-vel. Automatikus újracsatlakozás folyamatban..." } else { "Connection to your PrimeStation PC was interrupted. Reconnecting automatically..." },
        conn_retry_lbl = if is_hu { "Újracsatlakozás most" } else { "Reconnect Now" },
        ls_conn_title = if is_hu { "Élő közvetítés indítása..." } else { "Starting Live Stream..." },
        ls_conn_sub = if is_hu { "GPU hardveres kódoló és WASAPI hang csatlakoztatása..." } else { "Initializing GPU hardware encoder & WASAPI audio..." },
        ls_lat_lbl = if is_hu { "Késleltetés" } else { "Buffer Latency" },
        ls_net_lbl = if is_hu { "Hálózat" } else { "Network" },
        ls_drop_lbl = if is_hu { "Eldobott" } else { "Dropped" },
        ls_enc_short_lbl = if is_hu { "Kódoló" } else { "Encoder" },
        ls_heal_lbl = if is_hu { "Öngyógyítás" } else { "Recoveries" },
        ls_enc_lbl = if is_hu { "Transzkódoló / Kódoló (GPU / CPU)" } else { "Transcoder / Encoder (GPU / CPU)" },
        ls_scaler_lbl = if is_hu { "Skálázás / Átméretezés (GPU / CPU)" } else { "Resolution Scaler (GPU / CPU)" },
        ls_cursor_lbl = if is_hu { "Windows egérkurzor a képben" } else { "Show Windows Cursor in Stream" },
        ls_preset_lbl = if is_hu { "Kódolói profil" } else { "Encoder Preset" },
        ls_tune_lbl = if is_hu { "Tune / Optimalizálás" } else { "Encoder Tune" },
        ls_rc_lbl = if is_hu { "Bitráta vezérlés" } else { "Rate Control" },
        ls_kf_lbl = if is_hu { "Kulcskocka (GOP)" } else { "Keyframe (GOP)" },
        ls_threads_lbl = if is_hu { "CPU szálak" } else { "CPU Threads" },
        ls_br_title = if is_hu { "Bitráta" } else { "Bitrate" },
        ls_rec_lbl = if is_hu { "Ajánlott" } else { "Recommended" },
        ls_audio_br_lbl = if is_hu { "Hang bitráta" } else { "Audio Bitrate" },
        ls_audio_en_lbl = if is_hu { "Rendszerhang (WASAPI)" } else { "System Audio (WASAPI)" },
        ls_mode_lbl = if is_hu { "Mód" } else { "Mode" },
        ls_mode_tr = if is_hu { "Transzkód" } else { "Transcode" },
        ls_mode_src = if is_hu { "Forrás (Natív)" } else { "Source (Native)" },
        ls_codec_lbl = if is_hu { "Kodek" } else { "Codec" },
        ls_res_lbl = if is_hu { "Felbontás" } else { "Resolution" },
        ls_gp_en_lbl = if is_hu { "Távoli bevitel (Egér/Bill./Pad)" } else { "Remote Input (KBM & Gamepad)" },
        ls_apply_lbl = if is_hu { "Alkalmazás" } else { "Apply" },
        atv_title_lbl = if is_hu { "Apple TV / Moonlight Zero-Latency Host" } else { "Apple TV / Moonlight Zero-Latency Host" },
        atv_install_lbl = if is_hu { "Motor telepítése (Sunshine)" } else { "Install Engine (Sunshine)" },
        atv_start_lbl = if is_hu { "Apple TV Host indítása" } else { "Start Apple TV Host" },
        atv_stop_lbl = if is_hu { "Leállítás" } else { "Stop Host" },
        atv_intro_lbl = if is_hu { "Valódi <10 ms késleltetésű 4K 60/120fps HDR streamelés Apple TV-re (ingyenes Moonlight app). Az Apple TV-re kötött DualSense / Xbox kontroller közvetlenül irányítja a PrimeStation felületét és minden játékot!" } else { "True <10 ms 4K 60/120fps HDR streaming to Apple TV (via the free official Moonlight app). DualSense / Xbox controllers paired to your Apple TV directly control PrimeStation and all PC games!" },
        atv_pin_title = if is_hu { "Apple TV 4 jegyű PIN párosítás" } else { "Apple TV 4-Digit PIN Pairing" },
        atv_pin_ph = "1234",
        atv_dev_ph = if is_hu { "Eszköz neve (pl. Nappali Apple TV)" } else { "Device name (e.g. Living Room Apple TV)" },
        atv_pair_btn = if is_hu { "Párosítás" } else { "Pair Apple TV" },
        atv_pin_hint = if is_hu { "1. Nyisd meg az ingyenes Moonlight appot az Apple TV-n • 2. Kattints a PrimeStation gépre • 3. Írd be ide a TV-n megjelenő 4 számjegyet, majd indítsd a „PrimeStation”-t!" } else { "1. Open the free Moonlight app on Apple TV • 2. Select PrimeStation • 3. Enter the 4-digit PIN shown on your TV, then launch \"PrimeStation\"!" },
        atv_paired_lbl = if is_hu { "Párosított Apple TV / Moonlight eszközök" } else { "Paired Apple TV / Moonlight Devices" },
        atv_cfg_title = if is_hu { "Apple TV Host beállítások" } else { "Apple TV Host Settings" },
        atv_cfg_sub = if is_hu { "Mentéskor automatikusan frissül a Sunshine konfiguráció (közvetlen PrimeStation Desktop indítással)." } else { "Automatically syncs Sunshine config (direct PrimeStation Desktop entry)." },
        atv_host_lbl = if is_hu { "Host név (Apple TV listában)" } else { "Host Name (in Apple TV Moonlight)" },
        atv_cap_lbl = if is_hu { "Képrögzítési motor (Capture)" } else { "Screen Capture Backend" },
        atv_br_lbl = if is_hu { "Max. bitráta korlát" } else { "Max Bitrate Cap" },
        atv_enc_mode_lbl = if is_hu { "LAN titkosítás" } else { "LAN Encryption" },
        atv_gp_lbl = if is_hu { "Virtuális kontroller (Apple TV → PC)" } else { "Virtual Controller (Apple TV → PC)" },
        atv_autostart_lbl = if is_hu { "Automatikus indítás PrimeStationnel" } else { "Auto-start with PrimeStation" },
        atv_audio_lbl = if is_hu { "Hang átvitele Apple TV-re" } else { "Stream Audio to Apple TV" },
        atv_ext_audio_lbl = if is_hu { "PC hangszóró is szóljon" } else { "Keep PC Speakers On" },
        atv_dd_lbl = if is_hu { "Auto TV felbontás / Hz / HDR igazítás" } else { "Auto Match TV Res / Hz / HDR" },
        atv_back_home_lbl = if is_hu { "Select 2mp = Home/Overlay" } else { "Hold Select 2s = Home/Overlay" },
        lib_search_ph = if is_hu { "Játék vagy fejlesztő keresése..." } else { "Search game or developer..." },
        sort_recent = if is_hu { "Legutóbb játszott" } else { "Recently Played" },
        sort_title = if is_hu { "Név (A–Z)" } else { "Title (A–Z)" },
        sort_play = if is_hu { "Legtöbb játékidő" } else { "Most Played" },
        sort_fps = if is_hu { "Legjobb Átlag FPS" } else { "Highest Avg FPS" },
        fav_lbl = if is_hu { "Kedvencek" } else { "Favorites" },
        add_title = if is_hu { "Új torrent hozzáadása" } else { "Add New Torrent" },
        add_magnet_lbl = if is_hu { "Magnet hozzáadása" } else { "Add Magnet" },
        add_file_lbl = if is_hu { ".torrent feltöltése" } else { "Upload .torrent" },
        f_all = if is_hu { "Összes" } else { "All" },
        f_shot = if is_hu { "Screenshotok" } else { "Screenshots" },
        f_vid = if is_hu { "Videók" } else { "Videos" },
        f_local = if is_hu { "Helyi" } else { "Local" },
        f_saves = if is_hu { "Mentések" } else { "Game Saves" },
        f_backups = if is_hu { "Backupok" } else { "Backups" },
        sel_mode_lbl = if is_hu { "Kijelölés" } else { "Select" },
        sel_all_lbl = if is_hu { "Összes" } else { "Select All" },
        all_games_lbl = if is_hu { "Összes játék" } else { "All Games" },
        refresh_lbl = if is_hu { "Frissítés" } else { "Refresh" },
        dl_lbl = if is_hu { "Letöltés" } else { "Download" },
        del_lbl = if is_hu { "Törlés" } else { "Delete" },
        cancel_lbl = if is_hu { "Mégse" } else { "Cancel" },
        close_lbl = if is_hu { "Bezárás" } else { "Close" },
        is_hu_js = if is_hu { "true" } else { "false" },
        allow_t_js = if allow_torrents { "true" } else { "false" },
        allow_m_js = if allow_media { "true" } else { "false" },
        allow_s_js = if allow_stream { "true" } else { "false" },
    )
}
