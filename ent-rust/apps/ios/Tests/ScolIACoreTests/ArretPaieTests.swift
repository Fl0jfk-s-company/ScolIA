import XCTest
@testable import ScolIACore

/// « Arrêté de la paie » (socle 49, RH-M1) : miroir d'`ArretPaieTest.kt`.
final class ArretPaieTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func testResumeMotifEtArret() async throws {
        let s = FauxServeur([
            "GET /paie/periodes": (200, #"[{"id":"p0","employeur_id":"e","mois":"2026-11-01","etat":"arretee"},{"id":"p1","employeur_id":"e","mois":"2026-12-01","etat":"ouverte"}]"#),
            "GET /paie/periodes/p1/controles": (200, #"[{"code":"heures_manquantes","gravite":"bloquante","salarie_id":"s1","message":"Aucune heure","motivee":false},{"code":"tardive","gravite":"avertissement","salarie_id":"s2","message":"Tardive","motivee":false}]"#),
            "POST /paie/periodes/p1/anomalies-motivees": (204, ""),
            "POST /paie/periodes/p1/arret": (200, #"{"id":"p1","employeur_id":"e","mois":"2026-12-01","etat":"arretee"}"#),
        ])
        let c = client(s)
        let periodes = ArretPaie.trier(try await c.paiePeriodes())
        XCTAssertEqual(periodes.map(\.id), ["p1", "p0"])
        XCTAssertEqual(ArretPaie.moisEnLettres(periodes[0].mois), "décembre 2026")
        XCTAssertEqual(ArretPaie.libelleEtat(periodes[1].etat), "Arrêtée")
        let anomalies = try await c.paieControles("p1")
        XCTAssertEqual(ArretPaie.bloquantesRestantes(anomalies), 1)
        XCTAssertEqual(ArretPaie.resume(anomalies), "1 anomalie bloquante à motiver, 1 avertissement.")
        XCTAssertFalse(ArretPaie.arretable(periodes[0], anomalies))
        XCTAssertFalse(ArretPaie.motifValide("ab"))
        XCTAssertTrue(ArretPaie.motifValide("  Salarié en congé sans solde  "))
        try await c.paieMotiverAnomalie("p1", anomalies[0], motif: " Congé sans solde ", cle: "k1")
        let corps = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(corps.contains(#""salarie_id":"s1""#))
        XCTAssertTrue(corps.contains(#""motif":"Congé sans solde""#))
        let motivees = anomalies.map { AnomaliePaie(code: $0.code, gravite: $0.gravite, salarieId: $0.salarieId, message: $0.message, motivee: true) }
        XCTAssertTrue(ArretPaie.arretable(periodes[0], motivees))
        XCTAssertFalse(ArretPaie.arretable(periodes[1], motivees))
        XCTAssertEqual(ArretPaie.resume(motivees), "Aucune anomalie bloquante : la période peut être arrêtée. (1 avertissement)")
        let r = try await c.paieArreter("p1", cle: "k2")
        XCTAssertEqual(r.etat, "arretee")
        XCTAssertEqual(ArretPaie.resume([]), ArretPaie.aucuneAnomalie)
    }

    func testL_arreteSeMontreSelonLesDroits() {
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "paie.arreter", portee: "etablissement")]).contient(.arretPaie))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: [Droit(action: "paie.lire", portee: "etablissement")]).contient(.arretPaie))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.arretPaie))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("arret_paie", cas: [
            "periodes": { _ = try await $0.paiePeriodes() },
            "controles": { _ = try await $0.paieControles("p1") },
            "arret": { _ = try await $0.paieArreter("p1") },
        ])
    }
}
