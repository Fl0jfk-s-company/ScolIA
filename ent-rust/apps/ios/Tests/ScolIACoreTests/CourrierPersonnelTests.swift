import XCTest
@testable import ScolIACore

/// Mon courrier (documents, socle 7, D12) : miroir de `CourrierPersonnelTest.kt`.
final class CourrierPersonnelTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func courrier(_ suite: String = "a_traiter", service: String? = "Secrétariat", sensibilite: String = "C2") -> CourrierRecu {
        CourrierRecu(id: "c1", numero: "A-2026-0001", dateCourrier: "2026-10-05", correspondant: "Mairie", objet: "Convention de salle", sensibilite: sensibilite, service: service, suite: suite)
    }

    func testModuleSeulementPourLePersonnelDuCourrier() {
        let gere = Capacites.espace(me: me("secretaire"), droits: [Droit(action: "documents.courrier.gerer", portee: "etablissement")])
        XCTAssertTrue(gere.contient(.courrier))
        XCTAssertEqual(gere.modules.last, .profil)
        XCTAssertFalse(Capacites.espace(me: me("secretaire"), droits: []).contient(.courrier))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: [Droit(action: "documents.courrier.gerer", portee: "etablissement")]).contient(.courrier))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.courrier))
    }

    func testLignesEnClair() {
        XCTAssertEqual(CourrierPersonnel.titre(courrier()), "A-2026-0001 · Mairie · reçu le 05/10/2026")
        XCTAssertEqual(CourrierPersonnel.detail(courrier()), "Convention de salle · service : Secrétariat")
        XCTAssertEqual(CourrierPersonnel.detail(courrier(service: nil, sensibilite: "C3")), "Convention de salle · confidentiel")
        XCTAssertEqual(CourrierPersonnel.jour("illisible"), "illisible")
        XCTAssertEqual(CourrierPersonnel.libelleSuite("a_traiter"), "À traiter")
        XCTAssertEqual(CourrierPersonnel.libelleSuite("autre"), "autre")
    }

    func testUnCourrierNAvanceQueDansUnSens() {
        XCTAssertTrue(CourrierPersonnel.peutChanger(courrier()))
        XCTAssertFalse(CourrierPersonnel.peutChanger(courrier("traite")))
        XCTAssertEqual(CourrierPersonnel.confirmation(courrier(), .traite), "Marquer traité le courrier A-2026-0001 ? Il ne reviendra pas dans « à traiter ».")
        XCTAssertEqual(CourrierPersonnel.intention("c1", .classe), "courrier-suite:c1:classe")
        XCTAssertEqual(CourrierPersonnel.resultat(courrier("traite")), "Courrier A-2026-0001 : traité.")
    }

    func testRoutesAppelees() async throws {
        let un = #"{"id":"c1","sens":"arrivee","numero":"A-2026-0001","date_courrier":"2026-10-05","correspondant":"Mairie","objet":"x","sensibilite":"C2","document_id":null,"affecte_a_user_id":"u","service":null,"suite":"a_traiter","traite_le":null,"envoi_mode":null,"recommande_numero":null,"ar_document_id":null,"ar_recu_le":null}"#
        let s = FauxServeur([
            "GET /documents/courrier/mon": (200, "[\(un)]"),
            "GET /documents/courrier/en-retard": (200, "[]"),
            "POST /documents/courrier/c1/suite": (200, un.replacingOccurrences(of: "a_traiter", with: "traite")),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
        let l = try await c.monCourrier()
        XCTAssertEqual(l.first?.numero, "A-2026-0001")
        let r = try await c.courriersEnRetard()
        XCTAssertTrue(r.isEmpty)
        let t = try await c.changerSuiteCourrier("c1", .traite)
        XCTAssertEqual(t.suite, "traite")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("courrier_personnel", cas: [
            "mon_courrier": { _ = try await $0.monCourrier() },
            "en_retard": { _ = try await $0.courriersEnRetard() },
            "suite": { _ = try await $0.changerSuiteCourrier("00000000-0000-0000-0000-000000000001", .traite) },
        ])
    }
}
