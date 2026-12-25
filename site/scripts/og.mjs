// Draws the pictures links to a guide show: public/og/<lang>/<slug>.png, 1200x630, in the look of
// social.png. Run it by hand after adding a guide or changing a title, and commit the pictures:
//   npm i --no-save satori @resvg/resvg-js @fontsource/onest@5 && node scripts/og.mjs
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { Resvg } from "@resvg/resvg-js";
import satori from "satori";
import sharp from "sharp";
import { GUIDES, GUIDE_WORDS } from "../src/lib/guides/index.ts";

const require = createRequire(import.meta.url);
const fonts = [400, 700].flatMap((weight) =>
  ["latin", "latin-ext", "cyrillic"].map((set) => ({
    // One name per script: satori falls through the list, where the same name twice would win once.
    name: `Onest ${set}`,
    weight,
    data: readFileSync(require.resolve(`@fontsource/onest/files/onest-${set}-${weight}-normal.woff`)),
  })),
);
const logo = `data:image/svg+xml;base64,${readFileSync("public/favicon.svg").toString("base64")}`;
const el = (type, style, children, props = {}) => ({ type, props: { style, children, ...props } });
const img = (size) => el("img", { width: size, height: size }, undefined, { src: logo, width: size, height: size });

for (const [lang, guides] of Object.entries(GUIDES)) {
  mkdirSync(`public/og/${lang}`, { recursive: true });
  for (const g of guides) {
    const tree = el(
      "div",
      {
        width: 1200, height: 630, boxSizing: "border-box", display: "flex", flexDirection: "column", justifyContent: "space-between",
        padding: "76px 84px 0", backgroundColor: "#0E0A0B", color: "#F6EFEE",
        backgroundImage: "radial-gradient(circle at 1010px 300px, #3a1a10 0%, #0E0A0B 420px)",
        fontFamily: "Onest latin, Onest latin-ext, Onest cyrillic",
      },
      [
        el("div", { display: "flex", alignItems: "center", fontSize: 40, fontWeight: 700 }, [img(68), el("span", { marginLeft: 22 }, "PhoeCord")]),
        el("div", { display: "flex", alignItems: "center", justifyContent: "space-between" }, [
          el("div", { display: "flex", width: 700, fontSize: g.title.length > 34 ? 62 : 76, fontWeight: 700, lineHeight: 1.1, letterSpacing: -2 }, g.title),
          img(250),
        ]),
        el("div", { display: "flex", flexDirection: "column" }, [
          el("div", { display: "flex", fontSize: 32, color: "#A8979A", marginBottom: 44 }, `${GUIDE_WORDS[lang].title} · phoecord.dev`),
          el("div", { display: "flex", height: 10, width: 1200, marginLeft: -84, backgroundImage: "linear-gradient(90deg, #ff4d1a, #ff8a1f 60%, #ffd24a)" }, ""),
        ]),
      ],
    );
    const svg = await satori(tree, { width: 1200, height: 630, fonts });
    const png = new Resvg(svg).render().asPng();
    writeFileSync(`public/og/${lang}/${g.slug}.png`, await sharp(png).png({ palette: true, quality: 85, effort: 10 }).toBuffer());
  }
}
