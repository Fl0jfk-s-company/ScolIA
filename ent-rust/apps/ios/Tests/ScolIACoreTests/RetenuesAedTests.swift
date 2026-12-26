import XCTest
@testable import ScolIACore

/// Discipline D11 : appel de retenue et exclus de cours, miroir de `RetenuesAedTest.kt`.
final class RetenuesAedTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func s(_ id: String, _ jour: String, _ debut: String, _ etat: String = "planifiee") -> SeanceRetenue {
        SeanceRetenue(id: id, jour: jour, heureDebut: debut, heureFin: "19:00:00", capacite: 10, affectes: 2, etat: etat)
    }

    func x(_ id: String, _ exclu: String, _ arrivee: String? = nil) -> ExclusionCours {
        ExclusionCours(punitionId: id, numero: "N\(id)", eleveId: "e\(id)", eleveNom: "Léa Martin", excluLe: exclu, accompagnePar: "seul", arriveeLe: arrivee)
    }

    func testModulesPourQuiALesDroits() {
        XCTAssertTrue(Capacites.espace(me: me("vie_scolaire"), droits: [Droit(action: "discipline.retenues.gerer", portee: "etablissement")]).contient(.retenuesAed))
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "punitions.donner", portee: "mes_classes")]).contient(.retenuesAed))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.retenuesAed))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.retenuesAed))
        XCTAssertTrue(Capacites.espace(me: me("vie_scolaire"), droits: [Droit(action: "localisation.poser", portee: "etablissement")]).contient(.exclusionsCours))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "punitions.donner", portee: "mes_classes")]).contient(.exclusionsCours))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.exclusionsCours))
    }

    func testSeancesChronologiquesLesAnnuleesEnDernier() {
        let l = RetenuesAed.ordonner([s("1", "2027-03-09", "17:00:00"), s("2", "2027-03-08", "17:30:00", "annulee"), s("3", "2027-03-08", "16:00:00"), s("4", "2027-03-08", "12:00:00", "tenue")])
        XCTAssertEqual(l.map(\.id), ["4", "3", "1", "2"])
        XCTAssertTrue(RetenuesAed.pointable(l[1]))
        XCTAssertFalse(RetenuesAed.pointable(l[0]))
        XCTAssertEqual(RetenuesAed.hm("17:00:00"), "17:00")
    }

    func testUnEleveDejaPointeNAPlusDeChoixEtLaClotureExigeToutPointe() {
        func ligne(_ id: String, _ presence: String?) -> LigneRetenue { LigneRetenue(affectationId: "a\(id)", punitionId: "p\(id)", eleveId: "e\(id)", eleveNom: "Léa Martin", presence: presence) }
        let seance = SeanceRetenue(id: "1", jour: "2026-12-21", heureDebut: "17:00:00", heureFin: "19:00:00", capacite: 10, affectes: 2, etat: "planifiee")
        let l = ListeRetenue(seance: seance, lignes: [ligne("1", "present"), ligne("2", nil)])
        XCTAssertFalse(RetenuesAed.choisissable(l.lignes[0]))
        XCTAssertTrue(RetenuesAed.choisissable(l.lignes[1]))
        XCTAssertFalse(RetenuesAed.peutClore(l))
        XCTAssertTrue(RetenuesAed.peutClore(ListeRetenue(seance: seance, lignes: [ligne("1", "present"), ligne("2", "absent")])))
    }

    func testCorpsDePointageNEnvoieQueLesChoixValidesEtLeTravailDesPresents() {
        XCTAssertNil(RetenuesAed.corps(choix: [:], travail: [:]))
        XCTAssertNil(RetenuesAed.corps(choix: ["a": "inconnu"], travail: [:]))
        let b = RetenuesAed.corps(choix: ["b": "absent", "a": "present", "c": "retard"], travail: ["a": true, "b": true])!
        XCTAssertEqual(b.lignes.map(\.punitionId), ["a", "b", "c"])
        XCTAssertEqual(b.lignes[0].travailRendu, true)
        XCTAssertNil(b.lignes[1].travailRendu)
        XCTAssertNil(b.lignes[2].travailRendu)
        XCTAssertNotEqual(RetenuesAed.intentionPointer("s", b), RetenuesAed.intentionPointer("s", RetenuesAed.corps(choix: ["a": "absent"], travail: [:])!))
    }

    func testPointerEtCloreEnvoientUneCleEtUnCorpsJson() async throws {
        let srv = FauxServeur(["POST /discipline/retenues/seances/s1/pointer": (200, #"{"pointees":1}"#), "POST /discipline/retenues/seances/s1/clore": (204, "")])
        try await client(srv).pointerRetenue("s1", PointerRetenueBody(lignes: [PointageRetenue(punitionId: "p1", presence: "present", travailRendu: true)]), cle: "k1")
        try await client(srv).clorePointageRetenue("s1", cle: "k2")
        XCTAssertEqual(srv.recues[0].entetes["Idempotency-Key"], "k1")
        let corps = String(data: srv.recues[0].corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(corps.contains("\"punition_id\":\"p1\"") && corps.contains("\"travail_rendu\":true"))
        XCTAssertEqual(srv.recues[1].entetes["Idempotency-Key"], "k2")
        XCTAssertEqual(String(data: srv.recues[1].corps ?? Data(), encoding: .utf8), "{}")
    }

    func testExclusPasEncoreArrivesEnPremier() {
        let l = ExclusionsCours.ordonner([x("1", "2027-03-08T08:00:00Z", "2027-03-08T08:05:00Z"), x("2", "2027-03-08T10:00:00Z"), x("3", "2027-03-08T09:00:00Z")])
        XCTAssertEqual(l.map(\.punitionId), ["3", "2", "1"])
        XCTAssertEqual(ExclusionsCours.enAttente(l), 2)
        XCTAssertEqual(ExclusionsCours.resume(l), "2 élèves exclus ne sont pas encore arrivés.")
        XCTAssertEqual(ExclusionsCours.resume([]), "Aucun élève exclu de cours aujourd'hui.")
        XCTAssertEqual(ExclusionsCours.resume([l[2]]), "Tous les élèves exclus sont arrivés.")
    }

    func testArriveeEnvoieUneCle() async throws {
        let srv = FauxServeur(["POST /discipline/exclusions/p1/arrivee": (204, "")])
        try await client(srv).confirmerArriveeExclusion("p1", cle: "k1")
        XCTAssertEqual(srv.recues.first?.entetes["Idempotency-Key"], "k1")
        XCTAssertEqual(String(data: srv.recues.first?.corps ?? Data(), encoding: .utf8), "{}")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("retenues_aed", cas: [
            "seances": { _ = try await $0.seancesRetenue(du: "2027-03-08", au: "2027-03-14") },
            "liste": { _ = try await $0.listeRetenue("00000000-0000-0000-0000-000000000001") },
        ])
        try await ContratModule.verifier("exclusions_cours", cas: [
            "exclusions": { _ = try await $0.exclusionsDuJour("2027-03-08") },
        ])
    }

    func testPointageHorsLigneEnvoieSeulementCeQuiManque() throws {
        var j = JournalRetenue()
        j.noter("s1", PointerRetenueBody(lignes: ["p1", "p2", "p3", "p4"].map { PointageRetenue(punitionId: $0, presence: "present") }))
        var relu = JournalRetenue()
        try relu.importer(try j.exporter())
        XCTAssertEqual(relu.nbEnAttente(), 4)
        let lignes = [("p1", nil), ("p2", "present"), ("p3", "excuse")].map { (p: String, pr: String?) in
            LigneRetenue(affectationId: "a\(p)", punitionId: p, eleveId: "e", eleveNom: "N", presence: pr)
        }
        let liste = ListeRetenue(seance: s("s1", "2027-03-08", "16:00:00"), lignes: lignes)
        let traites = relu.enAttente("s1")
        let corps = relu.aEnvoyer(liste)
        XCTAssertEqual(corps?.lignes.map(\.punitionId), ["p1"])
        XCTAssertEqual(relu.solder(liste, traites: traites, envoye: corps), BilanRetenue(envoyes: 1, dejaPointes: 1, abandonnes: 1))
        XCTAssertEqual(relu.nbEnAttente(), 0)
    }

    func testExclusionNonTransmise() {
        XCTAssertTrue(ExclusionRepli.nonTransmise(ErreurApi.horsLigne))
        XCTAssertTrue(ExclusionRepli.nonTransmise(ErreurApi.serveur(503)))
        XCTAssertFalse(ExclusionRepli.nonTransmise(ErreurApi.nonAuthentifie))
    }
}
