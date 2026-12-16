import { describe, expect, it } from "vitest";
import { gradePalette, readCssFile } from "./paletteTestKit";
import { spec } from "./palettes/material-expressive";

describe("the Material Expressive palette (dark + light)", () => {
  it("is a real row over a real file with both readings graded", () => {
    expect(spec.id).toBe("material-expressive");
    expect(spec.cssFile).toBe("src/styles/material-expressive.css");
    expect(Object.keys(spec.modes).sort()).toEqual(["dark", "light"]);
    for (const mode of ["dark", "light"] as const) {
      const modeSpec = spec.modes[mode];
      expect(modeSpec, `${mode}: missing mode spec`).toBeTruthy();
      expect(modeSpec!.ladderGroups.length).toBeGreaterThan(1);
      expect(modeSpec!.declaredCount).toBeGreaterThan(0);
    }
    expect(readCssFile(spec.cssFile)).toContain(".theme-material-expressive-");
  });

  it("grades clean: completeness both directions, published hexes, ladder, contrast floors", () => {
    expect(gradePalette(spec)).toEqual([]);
  });
});
