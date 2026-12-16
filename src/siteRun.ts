import { canvasPages } from './doc';
import type { DesignDoc } from './doc';
import { transport } from './transport';
import { addPage, emptyReport, staticSite, wcagTags } from './siteReport';
import type { SiteReport } from './siteReport';

/**
 * 내보낸 사이트 점검: runs axe-core (MPL-2.0, used unchanged as a library) on the exported site in
 * this window. axe-core needs a browser that lays the page out, which the MCP server does not have,
 * so both the 점검 panel and the MCP tool `check_site` run it here: the site is written into a hidden
 * frame at the page's width (a frame of this page, so its document can be read; a blob: URL frame
 * never loaded in the app's WebKit window), each page is opened in turn through the site's own navigation, and every
 * problem is mapped back to its layer through `data-id`.
 */

interface Axe {
  version: string;
  configure(options: { locale: object }): void;
  run(context: Element, options: object): Promise<{ violations: never[]; incomplete: never[] }>;
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Checks the exported site, one page or all, and reports progress as "2/5". */
export async function checkSite(doc: DesignDoc, only?: string | null, progress?: (text: string) => void): Promise<SiteReport> {
  progress?.('사이트를 내보내는 중');
  const [{ default: axeSource }, { default: korean }, html] = await Promise.all([
    import('axe-core/axe.min.js?raw'),
    import('axe-core/locales/ko.json'),
    transport.exportHtml(doc),
  ]);
  const frames = doc.nodes.filter((n) => n.type === 'frame' && !n.component && !n.generated);
  const names = new Map(canvasPages(doc).map((p) => [p.id, p.name]));
  const frame = document.createElement('iframe');
  frame.setAttribute('aria-hidden', 'true');
  frame.tabIndex = -1;
  Object.assign(frame.style, { position: 'fixed', left: '-40000px', top: '0', height: '900px', border: '0', pointerEvents: 'none' });
  frame.style.width = `${frames[0]?.width ?? 1280}px`;
  try {
    // The site is written into an empty frame of this page, so it shares this origin and its document can be read.
    document.body.appendChild(frame);
    const first = frame.contentDocument;
    if (!first) throw new Error('사이트 창을 만들지 못했어요');
    progress?.('사이트를 여는 중');
    first.open();
    first.write(staticSite(html));
    first.close();
    for (let i = 0; i < 200 && frame.contentDocument?.readyState !== 'complete'; i++) await wait(50);
    const win = frame.contentWindow as (Window & { axe?: Axe }) | null;
    const idoc = frame.contentDocument;
    if (!win || !idoc) throw new Error('사이트 창에 접근하지 못했어요');
    const script = idoc.createElement('script');
    script.textContent = axeSource;
    idoc.head.appendChild(script);
    const axe = win.axe;
    if (!axe) throw new Error('axe-core를 불러오지 못했어요');
    // axe-core's own Korean messages (failure summaries); rule names also go through the Rust core's list (ops/report.rs), which covers the
    // rules ko.json lacks, so a result never shows English.
    axe.configure({ locale: korean });
    const report = emptyReport(axe.version);
    const all = Array.from(idoc.querySelectorAll<HTMLElement>('.page[id]'));
    const pages = all.filter((p) => !only || p.id === only);
    if (only && !pages.length) throw new Error(`사이트 페이지 "${only}"를 찾지 못했어요`);
    // axe-core reads the whole document on every run, so only the page being checked stays in it;
    // on a large site this is what keeps each page to seconds.
    const place = idoc.createComment('pages');
    all[0]?.before(place);
    for (const el of [...all, ...Array.from(idoc.querySelectorAll<HTMLElement>('[data-overlay]'))]) el.remove();
    for (const [i, page] of pages.entries()) {
      place.after(page);
      progress?.(`${i + 1}/${pages.length}`);
      const node = frames.find((f) => f.id === page.id);
      frame.style.width = `${node?.width ?? 1280}px`;
      // The site's own link handling opens the page, as a visitor would.
      const go = idoc.createElement('a');
      go.dataset.goto = page.id;
      go.href = `#${page.id}`;
      idoc.body.appendChild(go);
      go.click();
      go.remove();
      // A timer, not an animation frame: frames stop while the window is behind others, and an agent may ask then.
      await wait(60);
      const result = await Promise.race([
        axe.run(page, { runOnly: { type: 'tag', values: wcagTags() }, resultTypes: ['violations', 'incomplete'] }),
        wait(120000).then(() => Promise.reject(new Error(`페이지 ${page.id}를 2분 안에 점검하지 못했어요`))),
      ]);
      const layerOf = (target: string) => {
        const el = target ? idoc.querySelector(target) : null;
        return el?.closest('[data-id]')?.getAttribute('data-id') ?? null;
      };
      addPage(report, { id: page.id, name: String(node?.name ?? names.get(page.id) ?? page.id) }, result, layerOf, korean);
      page.remove();
    }
    return report;
  } finally {
    frame.remove();
  }
}
