"""Build a listening page with inlined clips from the bench or two Kitten builds."""
import base64
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
NAMES = {
    "pocket_you": "Pocket 100M · your voice", "phonon": "Phonon 31m", "kitten2_nano": "Kitten 2 nano",
    "pocket": "Pocket 100M",
}
CLONE_DIRS = {"pocket_you": "pocket"}

corpus = json.load(open(f"{HERE}/../corpus.json"))
texts = {x["id"]: " ".join(x["sentences"]) for x in corpus["passages"]}
texts["hard_clean"] = texts["hard"]
CLIPS = ("para", "hard", "hard_clean")


def inline(path):
    return "data:audio/mp4;base64," + base64.b64encode(Path(path).read_bytes()).decode()


def card(model, name, stat, sources):
    attrs = " ".join(f'data-{clip}="{sources[clip]}"' for clip in CLIPS)
    return f"""<div class="row"><div class="name">{name}</div>
<div class="stat">{stat}</div>
<audio controls preload="metadata" aria-label="{name}" data-model="{model}" {attrs}></audio></div>"""


def kitten_cards(binaries):
    clean = json.load(open(f"{HERE}/../corpus_clean.json"))
    cleaned_hard = next(" ".join(p["sentences"]) for p in clean["passages"] if p["id"] == "hard_clean")
    cards = []
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        for binary, name in zip(binaries, ("Swift / MLX", "Rust / ONNX Runtime"), strict=True):
            binary = Path(binary).resolve()
            sources = {}
            for clip in CLIPS:
                path = root / f"{clip}.txt"
                path.write_text(cleaned_hard if clip == "hard_clean" else texts[clip], encoding="utf-8")
                subprocess.run([binary, "site", path, root, "kitten/eleanor"],
                               cwd=binary.parent, stdout=subprocess.DEVNULL, check=True)
                sources[clip] = inline(root / "eleanor.m4a")
                (root / "eleanor.m4a").unlink()
            cards.append(card(name, name, "", sources))
    return cards


def benchmark_cards():
    summary = json.load(open(f"{HERE}/../results/summary.json"))
    cards = []
    for model, name in NAMES.items():
        stats = summary.get(model)
        if model in CLONE_DIRS:
            path = Path(HERE) / ".." / "clone" / CLONE_DIRS[model] / "metrics.json"
            if not path.exists():
                continue
            metrics = json.loads(path.read_text())["para"]
            stats = {"first_audio_short_s": {"median": metrics["first_audio_s"]},
                     "rtf_long": {"median": metrics["rtf"]}}
        if stats:
            sources = {clip: inline(f"{HERE}/{model}_{clip}.m4a") for clip in CLIPS}
            first, speed = stats["first_audio_short_s"]["median"], stats["rtf_long"]["median"]
            cards.append(card(model, name, f"{first:.2f}s · {speed:.2f}×", sources))
    return cards


if len(sys.argv) not in (1, 3):
    sys.exit("usage: build.py [<main berang-say> <Rust Kitten berang-say>]")
comparison = len(sys.argv) == 3
cards = kitten_cards(sys.argv[1:]) if comparison else benchmark_cards()

html = """<!doctype html><meta charset="utf-8"><style>
body{margin:0;font-family:var(--font-sans,system-ui);color:var(--foreground,#eee);background:var(--background,#111)}
.bar{display:flex;flex-wrap:wrap;gap:8px;margin-bottom:12px;align-items:center}
.group{display:flex;gap:4px}
button{font:inherit;font-size:13px;padding:6px 10px;border-radius:var(--radius,8px);border:1px solid var(--border,#444);
 background:transparent;color:var(--foreground,#eee);cursor:pointer}
button[aria-pressed=true]{background:var(--primary,#4af);color:var(--primary-foreground,#000);border-color:transparent}
.row{display:grid;grid-template-columns:150px 110px 1fr;gap:10px;align-items:center;padding:6px 0;border-top:1px solid var(--border,#333)}
.name{font-weight:600}.stat{color:var(--muted-foreground,#999);font-size:13px;font-variant-numeric:tabular-nums}
audio{width:100%;height:36px}
.text span{border-radius:4px;transition:background .08s}.text span.on{background:var(--primary,#4af);color:var(--primary-foreground,#000)}
.text{padding:12px 16px;border-radius:var(--radius,8px);background:var(--card,#1a1a1a);line-height:1.6;font-size:15px;margin-bottom:12px}
@media(max-width:520px){.row{grid-template-columns:1fr auto}.row audio{grid-column:1/-1}}
</style>
<div class="bar"><div class="group" id="clip"><button aria-pressed="true" data-v="para">Paragraph</button><button aria-pressed="false" data-v="hard">Hard text</button><button aria-pressed="false" data-v="hard_clean">Hard text, cleaned</button></div>
<div class="group" id="speed"><button aria-pressed="true" data-v="1">1×</button><button aria-pressed="false" data-v="1.5">1.5×</button><button aria-pressed="false" data-v="2">2×</button><button aria-pressed="false" data-v="3">3×</button></div></div>
<p class="text" id="text" data-para="__PARA__" data-hard="__HARD__" data-hard_clean="__HARD__"></p>
__BENCHMARK_HEADER__
""" + "\n".join(cards) + """
<script>
const audios=[...document.querySelectorAll('audio')];let rate=1;audios.forEach(a=>a.src=a.dataset.para);const text=document.getElementById('text');const T=__TIMINGS__;let clip='para',spans=[];
function render(){text.innerHTML='';spans=text.dataset[clip].split(' ').map((w,i)=>{if(i)text.append(' ');const s=document.createElement('span');s.textContent=w;text.append(s);return s})}
render();let cur=-1;
function tick(a){const t=(T[a.dataset.model]||{})[clip]||[];const x=a.currentTime;let i=t.findIndex(([s,e])=>x<e);if(i>=0&&x<t[i][0]-0.15)i=-1;
 if(i!==cur){spans[cur]?.classList.remove('on');spans[i]?.classList.add('on');cur=i}if(!a.paused)requestAnimationFrame(()=>tick(a))}
audios.forEach(a=>{a.addEventListener('play',()=>requestAnimationFrame(()=>tick(a)));a.addEventListener('seeked',()=>tick(a));a.addEventListener('ended',()=>{spans[cur]?.classList.remove('on');cur=-1})});
audios.forEach(a=>{a.preservesPitch=true;a.addEventListener('play',()=>{audios.forEach(o=>o!==a&&o.pause());a.playbackRate=rate})});
function group(id,fn){const g=document.getElementById(id);g.addEventListener('click',e=>{const b=e.target.closest('button');if(!b)return;
 g.querySelectorAll('button').forEach(x=>x.setAttribute('aria-pressed',x===b));fn(b.dataset.v)})}
group('clip',v=>{clip=v;cur=-1;render();audios.forEach(a=>{a.pause();a.src=a.dataset[v];a.playbackRate=rate})});
group('speed',v=>{rate=+v;audios.forEach(a=>a.playbackRate=rate)});
</script>"""
import html as h
timings = "{}" if comparison else Path(f"{HERE}/timings.json").read_text()
header = "" if comparison else ('<div class="row" style="border-top:0"><div class="stat">model</div>'
                                '<div class="stat">first audio · speed</div><div></div></div>')
html = (html.replace("__TIMINGS__", timings).replace("__BENCHMARK_HEADER__", header)
        .replace("__PARA__", h.escape(texts["para"])).replace("__HARD__", h.escape(texts["hard"])))
output = Path(HERE) / ("kitten.html" if comparison else "index.html")
output.write_text(html)
print(output)
