import XCTest
@testable import ScolIACore

/// Ce que j'ai reçu (socle 8, N8 et N14), miroir de `AvisRecusTest.kt`.
final class AvisRecusTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func a(_ id: String, statut: String = "remis", accuse: Bool = false, annule: Bool = false, le: String = "2026-12-26T08:00:00Z", ouvert: String? = nil) -> AvisRecu {
        AvisRecu(avisId: id, libelle: "Absence constatée", urgence: "u2", statut: statut, annule: annule, remisLe: le, ouvertLe: ouvert, canaux: ["inapp"], accuseAttendu: accuse)
    }

    func testEtatsEnClair() {
        XCTAssertEqual(AvisRecus.etat(a("1")), "Non lu")
        XCTAssertEqual(AvisRecus.etat(a("1", statut: "lu")), "Lu")
        XCTAssertEqual(AvisRecus.etat(a("1", ouvert: "2026-12-26T09:00:00Z")), "Lu")
        XCTAssertEqual(AvisRecus.etat(a("1", statut: "accuse")), "Pris en compte")
        XCTAssertEqual(AvisRecus.etat(a("1", accuse: true)), "À confirmer : « J'ai pris connaissance »")
        XCTAssertEqual(AvisRecus.etat(a("1", accuse: true, annule: true)), "Annulé par l'établissement")
    }

    func testAConfirmerDAbordPuisDuPlusRecent() {
        let l = [a("vieux", le: "2026-12-20T00:00:00Z"), a("recent", le: "2026-12-26T00:00:00Z"), a("urgent", accuse: true, le: "2026-12-10T00:00:00Z")]
        XCTAssertEqual(AvisRecus.trier(l).map(\.avisId), ["urgent", "recent", "vieux"])
        XCTAssertEqual(AvisRecus.aAccuser(l + [a("annule", accuse: true, annule: true)]), 1)
    }

    func testLibellesDeCanauxEtDeRaison() {
        XCTAssertEqual(AvisRecus.canaux(AvisRecu(avisId: "1", canaux: ["inapp", "push"])), "dans l'application, notification du téléphone")
        XCTAssertEqual(AvisRecus.canaux(AvisRecu(avisId: "1")), "dans l'application")
        XCTAssertTrue(AvisRecus.libelleRaison("responsable_lien_actif").contains("responsable"))
        XCTAssertFalse(AvisRecus.libelleRaison("code_inconnu").isEmpty)
        XCTAssertEqual(AvisRecus.libellesCanaux(PourquoiAvis(libelle: "x", raison: "y")), "Aucun envoi")
    }

    func testLesGestesAppellentLesBonnesRoutes() async throws {
        let s = FauxServeur([
            "POST /notifications/avis/a1/ouvrir": (204, ""),
            "POST /notifications/avis/a1/accuser": (204, ""),
            "POST /notifications/tout-lu": (200, #"{"nombre":2}"#),
        ])
        try await client(s).ouvrirAvis("a1", cle: "k1")
        try await client(s).accuserAvis("a1", cle: "k2")
        let n = try await client(s).toutMarquerLu(cle: "k3")
        XCTAssertEqual(n, 2)
        XCTAssertEqual(s.recues.count, 3)
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("avis_recus", cas: [
            "liste": { _ = try await $0.mesAvisRecus() },
            "pourquoi": { _ = try await $0.pourquoiAvis("a1") },
            "tout_lu": { _ = try await $0.toutMarquerLu() },
        ])
    }
}
