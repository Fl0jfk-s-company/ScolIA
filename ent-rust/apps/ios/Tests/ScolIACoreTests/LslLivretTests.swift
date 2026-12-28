import XCTest
@testable import ScolIACore

/// Livret scolaire du lycée (socle 23, B11), miroir mobile de `ent-api/src/lsl.rs` : fixtures du contrat, requêtes émises, visibilité, règles de saisie.
final class LslLivretTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func corps(_ r: RequeteHttp) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: r.corps ?? Data()) as? [String: Any] ?? [:]
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("lsl_livret", cas: [
            "mes_cours": { _ = try await $0.lslMesCours() },
            "appreciation": { try await $0.lslEnregistrerAppreciation(LslLivretSaisieBody(coursId: "c1", eleveId: "e1", texte: "Bon trimestre.", valider: false, version: 0)) },
            "moi": { _ = try await $0.lslMoi() },
            "demander": { try await $0.lslDemanderExplication("e1", LslLivretTexteBody(texte: "Pourquoi cet avis ?")) },
        ])
    }

    func testLecturesDecodeesDepuisLeJsonDuServeur() async throws {
        let s = FauxServeur([
            "GET /lsl/mes-cours": (200, #"[{"cours_id":"c1","libelle":"Histoire","eleves":[{"eleve_id":"e1","nom":"Martin","prenom":"Léa","classe":"1re A","texte":"Bien.","etat":"brouillon","version":2},{"eleve_id":"e2","nom":"Petit","prenom":"Hugo","classe":"1re A","texte":null,"etat":null,"version":0}]}]"#),
            "GET /lsl/moi": (200, #"[{"eleve_id":"e1","nom":"Martin","prenom":"Léa","avis":"favorable","vise_le":"2026-12-05T14:30:00Z","engagements":["Déléguée de classe"],"demandes":[{"id":"d1","message":"Pourquoi ?","demandee_le":"2026-12-10T09:00:00Z","reponse":null}]},{"eleve_id":"e2","nom":"Petit","prenom":"Hugo","avis":null,"vise_le":null,"engagements":[],"demandes":[]}]"#),
        ])
        let c = client(s)
        let cours = try await c.lslMesCours()
        XCTAssertEqual(cours.count, 1)
        XCTAssertEqual(cours[0].eleves[0].version, 2)
        XCTAssertEqual(cours[0].eleves[0].etat, "brouillon")
        XCTAssertNil(cours[0].eleves[1].texte)
        XCTAssertEqual(LslLivret.restantes(cours[0]), 2)
        XCTAssertEqual(LslLivret.resume(cours[0].eleves[0]), "1re A — Brouillon")
        let livrets = try await c.lslMoi()
        XCTAssertEqual(livrets.count, 2)
        XCTAssertEqual(LslLivret.libelleAvis(try XCTUnwrap(livrets[0].avis)), "Favorable")
        XCTAssertFalse(LslLivret.peutDemander(livrets[0]), "une demande attend encore sa réponse")
        XCTAssertNil(livrets[1].avis)
        XCTAssertFalse(LslLivret.peutDemander(livrets[1]), "avis pas encore visé")
    }

    func testEcrituresEmettentLesBonnesRequetes() async throws {
        let s = FauxServeur([
            "POST /lsl/appreciations": (200, "{}"),
            "POST /lsl/eleves/e%2F1/explications": (200, "{}"),
        ])
        let c = client(s)
        let e = LslLivretAppreciation(eleveId: "e1", nom: "Martin", prenom: "Léa", classe: "1re A")
        try await c.lslEnregistrerAppreciation(LslLivret.corpsAppreciation(coursId: "c1", eleve: e, texte: "  Bon trimestre.  ", valider: true), cle: "k1")
        let r = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(r.entetes["Idempotency-Key"], "k1")
        let b = try corps(r)
        XCTAssertEqual(b["cours_id"] as? String, "c1")
        XCTAssertEqual(b["eleve_id"] as? String, "e1")
        XCTAssertEqual(b["texte"] as? String, "Bon trimestre.")
        XCTAssertEqual(b["valider"] as? Bool, true)
        XCTAssertEqual(b["version"] as? Int, 0)
        try await c.lslDemanderExplication("e/1", LslLivret.corpsMessage("  Pourquoi cet avis ?  "), cle: "k2")
        XCTAssertEqual(try corps(s.recues[1])["texte"] as? String, "Pourquoi cet avis ?")
        XCTAssertEqual(s.recues[1].entetes["Idempotency-Key"], "k2")
    }

    func testRegleDeSaisie() {
        XCTAssertEqual(LslLivret.erreurAppreciation("   "), "Rédigez l'appréciation.")
        XCTAssertNil(LslLivret.erreurAppreciation("Bon trimestre."))
        XCTAssertNil(LslLivret.erreurAppreciation(String(repeating: "a", count: 600)))
        XCTAssertNil(LslLivret.erreurAppreciation(" " + String(repeating: "a", count: 600) + " "))
        XCTAssertNotNil(LslLivret.erreurAppreciation(String(repeating: "a", count: 601)))
        XCTAssertNotNil(LslLivret.erreurMessage("ab"))
        XCTAssertNil(LslLivret.erreurMessage(" abc "))
        XCTAssertEqual(LslLivret.longueur(" e\u{301}te\u{301} "), 5)
        XCTAssertNil(LslLivret.erreurMessage(String(repeating: "a", count: 800)))
        XCTAssertNotNil(LslLivret.erreurMessage(String(repeating: "a", count: 801)))
    }

    func testLibelles() {
        XCTAssertEqual(LslLivret.libelleAvis("tres_favorable"), "Très favorable")
        XCTAssertEqual(LslLivret.libelleAvis("doit_faire_ses_preuves"), "Doit faire ses preuves")
        XCTAssertEqual(LslLivret.libelleAvis("nouveau"), "nouveau")
        XCTAssertEqual(LslLivret.libelleEtat(nil), "Pas encore rédigée")
        XCTAssertEqual(LslLivret.libelleEtat("validee"), "Validée")
        let d = LslLivretDemande(id: "d1", message: "Pourquoi ?", demandeeLe: "2026-12-10T09:00:00Z")
        XCTAssertEqual(LslLivret.libelleDemande(d), "En attente de réponse")
        XCTAssertEqual(LslLivret.libelleDemande(LslLivretDemande(id: "d1", message: "Pourquoi ?", demandeeLe: "2026-12-10T09:00:00Z", reponse: "Voici.")), "Réponse reçue")
    }

    func testLesIntentionsDependentDuContenu() {
        let e = LslLivretAppreciation(eleveId: "e1", nom: "N", prenom: "P", classe: "1re A")
        let a = LslLivret.corpsAppreciation(coursId: "c1", eleve: e, texte: "A.", valider: false)
        let b = LslLivret.corpsAppreciation(coursId: "c1", eleve: e, texte: "A.", valider: true)
        XCTAssertNotEqual(LslLivret.intentionAppreciation(a), LslLivret.intentionAppreciation(b))
        XCTAssertNotEqual(LslLivret.intentionDemande("e1", LslLivretTexteBody(texte: "a")), LslLivret.intentionDemande("e1", LslLivretTexteBody(texte: "b")))
    }

    func testVisibilite() {
        let d = LslLivret.declaration
        func ctx(_ p: Profil, _ droits: [Droit] = []) -> ContexteModule {
            ContexteModule(profil: p, droits: droits, enseigne: false, dejaVisibles: [])
        }
        XCTAssertTrue(d.visiblePour(ctx(.eleve)))
        XCTAssertTrue(d.visiblePour(ctx(.famille)))
        XCTAssertTrue(d.visiblePour(ctx(.personnel, [Droit(action: "lsl.saisir", portee: "etablissement")])))
        XCTAssertFalse(d.visiblePour(ctx(.personnel)))
        XCTAssertFalse(d.visiblePour(ctx(.personnel, [Droit(action: "lsl.viser", portee: "etablissement")])), "le visa reste sur le web")
        XCTAssertEqual(Module.lslLivret.ordre, 99)
    }
}
