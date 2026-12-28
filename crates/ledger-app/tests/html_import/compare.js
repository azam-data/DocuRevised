// Render each sample template with Chromium and with Ledger, score the pixels
// that differ and write a side-by-side picture (P12-S6). Run from the repo root:
//   node crates/ledger-app/tests/html_import/compare.js
const { chromium } = require('playwright');
const { execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const here = __dirname;
const out = path.resolve(here, '../../../../docs/html-templates');
const px = mm => Math.round((mm / 25.4) * 96);

(async () => {
  const browser = await chromium.launch();
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'html-compare-'));
  for (const file of fs.readdirSync(here).filter(f => f.endsWith('.html')).sort()) {
    const name = path.basename(file, '.html');
    const source = path.join(here, file);
    const margin = Number(/@page[^}]*margin:\s*([\d.]+)mm/.exec(fs.readFileSync(source, 'utf8'))?.[1] ?? 20);

    const page = await browser.newPage({ viewport: { width: px(210), height: px(297) } });
    await page.emulateMedia({ media: 'print' });
    await page.goto('file://' + source);
    // On screen a browser ignores @page; give the page its margins.
    await page.addStyleTag({ content: `html { padding: ${margin}mm; box-sizing: border-box; background: white }` });
    const browsed = await page.screenshot({ clip: { x: 0, y: 0, width: px(210), height: px(297) } });

    const ledgerPng = path.join(scratch, name + '.png');
    execFileSync('cargo', ['run', '-q', '-p', 'ledger-app', '--example', 'html_render', '--', source, ledgerPng], { stdio: 'inherit' });

    const urls = [browsed, fs.readFileSync(ledgerPng)].map(b => 'data:image/png;base64,' + b.toString('base64'));
    const result = await page.evaluate(async ([a, b, w, h]) => {
      const load = src => new Promise(done => { const i = new Image(); i.onload = () => done(i); i.src = src; });
      const images = [await load(a), await load(b)];
      // Compared at half size, so a pixel's shift in a letter does not count.
      const data = images.map(image => {
        const c = new OffscreenCanvas(w / 2 | 0, h / 2 | 0).getContext('2d');
        c.drawImage(image, 0, 0, c.canvas.width, c.canvas.height);
        return c.getImageData(0, 0, c.canvas.width, c.canvas.height).data;
      });
      let differ = 0, inked = 0;
      for (let i = 0; i < data[0].length; i += 4) {
        const grey = d => (d[i] + d[i + 1] + d[i + 2]) / 3;
        if (grey(data[0]) < 250 || grey(data[1]) < 250) inked++;
        if (Math.abs(grey(data[0]) - grey(data[1])) > 32) differ++;
      }
      const both = document.createElement('canvas');
      both.width = w * 2 + 16;
      both.height = h;
      const g = both.getContext('2d');
      g.fillStyle = '#888';
      g.fillRect(0, 0, both.width, h);
      g.drawImage(images[0], 0, 0, w, h);
      g.drawImage(images[1], w + 16, 0, w, h);
      return { page: 100 * differ / (data[0].length / 4), ink: 100 * differ / inked, png: both.toDataURL('image/png') };
    }, [...urls, px(210), px(297)]);

    fs.writeFileSync(path.join(out, name + '.png'), Buffer.from(result.png.split(',')[1], 'base64'));
    console.log(`${name}: ${result.page.toFixed(1)}% of the page differs (${result.ink.toFixed(0)}% of the inked part)`);
    await page.close();
  }
  await browser.close();
  fs.rmSync(scratch, { recursive: true, force: true });
})();
