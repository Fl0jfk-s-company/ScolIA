import XCTest
@testable import ScolIACore

/// « Réviser une note » (socle 21 V7, élève et famille) : miroir de `RevisionsNotesTest.kt`.
final class RevisionsNotesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let liste = #"[{"id":"r1","eleve_id":"e1","evaluation_id":"ev1","evaluation_titre":"Contrôle 1","matiere_libelle":"Maths","message":"Un exercice oublié ?","etat":"repondue","cree_le":"2026-10-02T08:00:00Z","reponse":"Corrigé.","repondue_le":"2026-10-03T08:00:00Z"},{"id":"r2","eleve_id":"e1","evaluation_id":"ev2","evaluation_titre":"Dictée","matiere_libelle":"Français","message":"Ma note semble basse.","etat":"ouverte","cree_le":"2026-10-05T08:00:00Z"},{"id":"r3","eleve_id":"e1","evaluation_id":"ev3","evaluation_titre":"Exposé","matiere_libelle":"Histoire","message":"Erreur de saisie ?","etat":"ouverte","cree_le":"2026-10-06T08:00:00Z"}]"#

    func testLectureTriEtEtats() async throws {
        let s = FauxServeur(["GET /eva/v7/eleves/e%201/revisions": (200, liste)])
        let l = RevisionsNotes.trier(try await client(s).revisionsEleve("e 1"))
        XCTAssertEqual(l.map(\.id), ["r3", "r2", "r1"])
        XCTAssertTrue(RevisionsNotes.retirable(l[0]))
        XCTAssertFalse(RevisionsNotes.retirable(l[2]))
        XCTAssertEqual(RevisionsNotes.libelleEtat("ouverte"), "En attente de réponse")
        XCTAssertEqual(RevisionsNotes.libelleEtat("repondue"), "Réponse reçue")
        XCTAssertEqual(RevisionsNotes.libelleEtat("retiree"), "Demande retirée")
        XCTAssertEqual(l[2].reponse, "Corrigé.")
    }

    func testMessageBorneEtNettoye() {
        XCTAssertNil(RevisionsNotes.message("ab"))
        XCTAssertNil(RevisionsNotes.message("  a  "))
        XCTAssertEqual(RevisionsNotes.message("  abc "), "abc")
        XCTAssertNil(RevisionsNotes.message(String(repeating: "x", count: RevisionsNotes.messageMax + 1)))
        XCTAssertNotNil(RevisionsNotes.message(String(repeating: "x", count: RevisionsNotes.messageMax)))
    }

    func testDemanderEtRetirer() async throws {
        let s = FauxServeur([
            "POST /eva/v7/revisions": (201, #"{"id":"r9","eleve_id":"e1","evaluation_id":"ev1","evaluation_titre":"Contrôle 1","matiere_libelle":"Maths","message":"Bonjour","etat":"ouverte","cree_le":"2026-10-07T08:00:00Z"}"#),
            "POST /eva/v7/revisions/r9/retirer": (204, ""),
        ])
        let c = client(s)
        let saisie = RevisionSaisie(eleveId: "e1", evaluationId: "ev1", message: "Bonjour")
        let r = try await c.demanderRevision(saisie, cle: "k1")
        XCTAssertEqual(r.id, "r9")
        let corps = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertEqual(corps, #"{"eleve_id":"e1","evaluation_id":"ev1","message":"Bonjour"}"#)
        XCTAssertEqual(RevisionsNotes.intentionDemander(saisie), "revisions-notes-demander:e1:ev1:Bonjour")
        try await c.retirerRevision("r9", cle: "k2")
        let derniere = try XCTUnwrap(s.recues.last)
        XCTAssertEqual(derniere.methode, "POST")
        XCTAssertTrue(derniere.url.path.hasSuffix("/eva/v7/revisions/r9/retirer"))
    }

    func testEvaluationsDemandables() throws {
        let res = { (id: String, possible: Bool) in
            #"{"evaluation_id":"\#(id)","titre":"T \#(id)","date_eval":"2026-10-01","statut":"","abreviation":"","valeur_m":12000,"bareme_m":20000,"coef_m":1000,"revision_possible":\#(possible)}"#
        }
        let json = #"{"eleve_id":"e1","periode_id":"p1","periode_libelle":"T1","echelle_m":20000,"provisoire":false,"matieres":[{"matiere_libelle":"Maths","coef_m":1000,"hors_moyenne_generale":false,"explication":[],"resultats":[\#(res("ev1", true)),\#(res("ev2", true)),\#(res("ev3", false))]}],"explication_generale":[],"retirees":[]}"#
        let releve = try ApiClient.decodeur.decode(ReleveV7.self, from: Data(json.utf8))
        let ouverte = RevisionNote(id: "r1", eleveId: "e1", evaluationId: "ev2", evaluationTitre: "T ev2", matiereLibelle: "Maths", message: "Bonjour", etat: "ouverte", creeLe: "2026-10-09T08:00:00Z")
        let retiree = RevisionNote(id: "r0", eleveId: "e1", evaluationId: "ev1", evaluationTitre: "T ev1", matiereLibelle: "Maths", message: "Bonjour", etat: "retiree", creeLe: "2026-10-08T08:00:00Z")
        // ev2 a déjà une demande ouverte, ev3 n'est pas révisable ; une demande retirée ne bloque pas ev1.
        XCTAssertEqual(RevisionsNotes.demandables(releve, [ouverte, retiree]).map(\.evaluationId), ["ev1"])
    }

    func testLeModuleSeMontreAuxElevesEtAuxFamilles() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.revisionsNotes))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.revisionsNotes))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.revisionsNotes))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: []).contient(.revisionsNotes))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("revisions_notes", cas: [
            "liste": { _ = try await $0.revisionsEleve("e1") },
            "demander": { _ = try await $0.demanderRevision(RevisionSaisie(eleveId: "e1", evaluationId: "ev1", message: "Bonjour")) },
            "retirer": { try await $0.retirerRevision("r1") },
        ])
    }
}
