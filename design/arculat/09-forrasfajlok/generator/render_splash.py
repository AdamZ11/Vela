import sys, os, subprocess
from playwright.sync_api import sync_playwright
html, outdir = sys.argv[1], sys.argv[2]
frames = os.path.join(outdir, "_frames"); os.makedirs(frames, exist_ok=True)
with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox"])
    pg = b.new_page(viewport={"width": 640, "height": 480})
    pg.goto("file://" + html)
    pg.wait_for_timeout(300)
    pg.evaluate("document.getAnimations().forEach(a=>a.pause())")
    fps, dur = 30, 4.6
    for i in range(int(fps*dur)):
        t = i*1000/fps
        pg.evaluate(f"document.getAnimations().forEach(a=>{{a.currentTime={t}}})")
        pg.screenshot(path=os.path.join(frames, f"f{i:04d}.png"))
    b.close()
subprocess.run(["ffmpeg","-y","-loglevel","error","-framerate","30","-i",os.path.join(frames,"f%04d.png"),"-c:v","libx264","-pix_fmt","yuv420p","-crf","18",os.path.join(outdir,"vela-splash-elonezet.mp4")],check=True)
subprocess.run(["ffmpeg","-y","-loglevel","error","-framerate","30","-i",os.path.join(frames,"f%04d.png"),"-vf","fps=20,scale=480:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse","-loop","0",os.path.join(outdir,"vela-splash-elonezet.gif")],check=True)
import shutil; shutil.copy(os.path.join(frames,"f0045.png"),"/tmp/sp45.png"); shutil.copy(os.path.join(frames,"f0120.png"),"/tmp/sp120.png")
shutil.rmtree(frames)
print("ok")
