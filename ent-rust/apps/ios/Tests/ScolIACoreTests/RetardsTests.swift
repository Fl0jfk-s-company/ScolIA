import XCTest
@testable import ScolIACore

/// Retards et billets d'entrée (socle 12, AS7a) : miroir de `RetardsTest.kt`.
final class RetardsTests: XCTestCase {
    func me(_ role: String, eleveId: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleveId, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLePersonnelQuiPeutLocaliserUnEleve() {
        let aed = Capacites.espace(me: me("aed"), droits: [Droit(action: "localisation.poser", portee: "etablissement")])
        XCTAssertTrue(aed.contient(RetardsModule.retards))
        XCTAssertEqual(aed.modules.last, .profil)
        XCTAssertFalse(Capacites.espace(me: me("aed"), droits: []).contient(RetardsModule.retards))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: [Droit(action: "localisation.poser", portee: "etablissement")]).contient(RetardsModule.retards))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleveId: "x1"), droits: []).contient(RetardsModule.retards))
    }

    func testLectureDeLHeure() {
        XCTAssertEqual(Retards.heure("08:20"), "08:20:00")
        XCTAssertEqual(Retards.heure(" 8:05 "), "08:05:00")
        XCTAssertEqual(Retards.heure("08h20"), "08:20:00")
        XCTAssertNil(Retards.heure("24:00"))
        XCTAssertNil(Retards.heure("08:60"))
        XCTAssertNil(Retards.heure("huit heures"))
        XCTAssertNil(Retards.heure(""))
        XCTAssertNil(Retards.erreurHeure("08:20"))
        XCTAssertNotNil(Retards.erreurHeure("x"))
    }

    func testMinutesFacultativesEntre1Et600() {
        XCTAssertNil(Retards.erreurMinutes(""))
        XCTAssertNil(Retards.erreurMinutes("15"))
        XCTAssertNotNil(Retards.erreurMinutes("0"))
        XCTAssertNotNil(Retards.erreurMinutes("601"))
        XCTAssertNotNil(Retards.erreurMinutes("abc"))
        XCTAssertEqual(Retards.minutes("15"), 15)
        XCTAssertNil(Retards.minutes("0"))
    }

    func testCorpsDuBillet() throws {
        let c = Retards.corps(eleveId: "e1", arrivee: "8:20", motif: "transport", minutes: "")
        XCTAssertEqual(c.arrivee, "08:20:00")
        XCTAssertNil(c.minutes)
        XCTAssertEqual(Retards.corps(eleveId: "e1", arrivee: "8:20", motif: "autre", minutes: "12").minutes, 12)
        let json = String(data: try ApiClient.encodeur.encode(c), encoding: .utf8) ?? ""
        XCTAssertTrue(json.contains("\"eleve_id\":\"e1\"") && json.contains("\"motif_code\":\"transport\""))
    }

    func testLectureDUnRetardDuServeur() throws {
        let brut = """
        {"id":"r1","eleve_id":"e1","eleve_nom":"Léa Martin","jour":"2026-12-12","arrivee":"08:20:00","minutes":20,
         "motif_code":"transport","motif_libelle":"Transport","billet":"2026-2027/0001","lot_id":null,"compte":true,
         "lignes_corrigees":1,"annule":false,"inconnu":1}
        """.data(using: .utf8)!
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        let r = try d.decode(RetardMobile.self, from: brut)
        XCTAssertEqual(Retards.resume(r), "08:20 · 20 min · Transport · billet 2026-2027/0001")
        XCTAssertEqual(Retards.confirmation(r), "Billet d'entrée 2026-2027/0001 enregistré (20 min).")
    }

    func testLesMotifsOntUnLibelle() {
        for m in Retards.motifs { XCTAssertNotEqual(Retards.libelleMotif(m), m) }
    }
}
