import { describe, expect, it } from "vitest";
import { detectLang } from "./i18n";
import { accountName, displayDate, providerHost } from "./format";

describe("interface examples", () => {
  it("parses start and result messages", () => {
    const start = JSON.parse('{"interface":1,"program":"0.3.0","type":"start"}') as { type: string };
    const result = JSON.parse('{"success":true,"type":"result","data":{}}') as { type: string };
    expect(start.type).toBe("start");
    expect(result.type).toBe("result");
  });
});

describe("format", () => {
  it("shows dates in day.month.year", () => {
    expect(displayDate("2026-12-12")).toBe("12.12.2026");
  });
  it("detects German", () => {
    expect(detectLang("de-DE")).toBe("de");
    expect(detectLang("en-US")).toBe("en");
  });
  it("fills a known mail host", () => {
    expect(providerHost("ich@gmail.com")?.host).toBe("smtp.gmail.com");
  });
  it("builds a stable account name", () => {
    expect(accountName("o2", "privat@example.com")).toBe("o2-privat");
  });
});
