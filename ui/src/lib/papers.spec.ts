import { describe, expect, it } from "vitest";
import { daysUntil, dueCount, paperState } from "./papers";

describe("papiers", () => {
  const today = new Date(2026, 9, 26, 15, 30);

  it("compte les jours depuis minuit, sans décalage horaire", () => {
    expect(daysUntil("2026-10-27", today)).toBe(1);
    expect(daysUntil("2026-10-26", today)).toBe(0);
    expect(daysUntil("2026-10-01", today)).toBe(-25);
  });

  it("expiré, bientôt (moins de six mois) ou valable", () => {
    expect(paperState("2026-10-26", today)).toBe("expired");
    expect(paperState("2027-03-01", today)).toBe("soon");
    expect(paperState("2031-03-12", today)).toBe("ok");
    expect(dueCount([{ expires: "2020-01-01" }, { expires: "2027-01-01" }, { expires: "2031-01-01" }, { expires: null }], today)).toBe(2);
  });
});
