import assert from "node:assert/strict";
import test from "node:test";
import { PROXY_PUBLIC_ROUTE_MATCHERS } from "@/app/lib/public-routes";

/** Même logique que `createPublicRouteMatcher` de proxy.ts : seul « (.*) » est un joker, le reste est littéral. */
function isPublic(pathname: string): boolean {
  return PROXY_PUBLIC_ROUTE_MATCHERS.some((pattern) => {
    const source = pattern.replace(/(\(\.\*\))|([.+?^${}()|[\]\\])/g, (m, wildcard) => (wildcard ? ".*" : `\\${m}`));
    return new RegExp(`^${source}$`).test(pathname);
  });
}

const TOKEN = "0b9f4c1e-3f55-4d0a-9f3e-2a1b7c6d5e4f.Ab3xK9_-Ab3xK9_-Ab3xK9_-Ab3xK9_-Ab3xK9_-abc";

test("les liens de réponse sont publics", () => {
  assert.ok(isPublic(`/remplacement-reponse/${TOKEN}`));
  assert.ok(isPublic(`/api/remplacements/public/${TOKEN}`));
});

test("le module staff n'est pas public", () => {
  for (const p of [
    "/remplacements",
    "/remplacements/planning",
    "/remplacement-reponse",
    "/api/remplacements/me",
    "/api/remplacements/publicX",
    "/api/remplacements/public",
    "/api/remplacements/demandes",
    "/api/remplacements/demandes/abc/envoyer",
    "/api/remplacements/reglages",
  ]) {
    assert.ok(!isPublic(p), p);
  }
});
