import assert from "node:assert/strict";
import test from "node:test";
import { isValidSender, maskPhone, normalizeFrenchMobile, smsSegments, toGsmText } from "./gsm";

test("toGsmText : conversions", () => {
  assert.equal(toGsmText("être âgé, île, côte, où, œuvre"), "etre agé, ile, cote, où, oeuvre");
  assert.equal(toGsmText("l’élève « Ça » – “ok” …"), 'l\'élève " Ça " - "ok" ...');
  assert.equal(toGsmText("a b façade À È"), "a b facade A E");
  assert.equal(toGsmText("é è ù à ì ò É Ç"), "é è ù à ì ò É Ç");
  assert.equal(toGsmText("😀"), "?");
  assert.equal(toGsmText("5 € [x]"), "5 € [x]");
});

test("smsSegments", () => {
  assert.equal(smsSegments(""), 0);
  assert.equal(smsSegments("a".repeat(160)), 1);
  assert.equal(smsSegments("a".repeat(161)), 2);
  assert.equal(smsSegments("a".repeat(306)), 2);
  assert.equal(smsSegments("a".repeat(307)), 3);
  assert.equal(smsSegments("€".repeat(80)), 1);
  assert.equal(smsSegments("€".repeat(81)), 2);
  assert.equal(smsSegments("ê".repeat(70)), 1);
  assert.equal(smsSegments("ê".repeat(71)), 2);
  assert.equal(smsSegments("ê".repeat(134)), 2);
  assert.equal(smsSegments("ê".repeat(135)), 3);
});

test("normalizeFrenchMobile", () => {
  for (const ok of ["06 12 34 56 78", "06.12.34.56.78", "07-12-34-56-78", "+33612345678", "0033 6 12 34 56 78", "+33 (0)6 12 34 56 78"]) {
    assert.equal(normalizeFrenchMobile(ok), ok.includes("07") ? "+33712345678" : "+33612345678", ok);
  }
  for (const bad of ["01 23 45 67 89", "0512345678", "061234567", "06123456789", "abc", "", "+4412345678901", "+336123"]) {
    assert.equal(normalizeFrenchMobile(bad), null, bad);
  }
  assert.equal(normalizeFrenchMobile("+262692123456"), "+262692123456");
  assert.equal(normalizeFrenchMobile("+590690123456"), "+590690123456");
  assert.equal(normalizeFrenchMobile("+26269212"), null);
});

test("maskPhone", () => {
  assert.equal(maskPhone("+33612345678"), "06••••••78");
  assert.equal(maskPhone("+262692123456"), "+262••••••56");
});

test("isValidSender", () => {
  for (const ok of ["SCOLIA", "Ecole 12", "ABC", "12345678AB1"]) assert.equal(isValidSender(ok), true, ok);
  for (const bad of ["AB", "ABCDEFGHIJKL", "123456", "Ecole-1", "É cole", ""]) assert.equal(isValidSender(bad), false, bad);
});
