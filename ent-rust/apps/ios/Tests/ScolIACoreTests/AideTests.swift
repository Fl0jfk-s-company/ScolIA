import XCTest
@testable import ScolIACore

/// Aide et état du service (socle 28, MS9 et MS10), miroir de `AideTest.kt`.
final class AideTests: XCTestCase {
    private func me(_ role: String) -> Me {
        Me(userId: "u", email: "x@y.fr", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete", assurance: "passkey", client: "mobile", passkeyObligatoire: false)
    }

    func testTousLesProfilsOntLAide() {
        for r in ["parent", "eleve", "prof", "compta"] {
            XCTAssertTrue(Capacites.espace(me: me(r), droits: []).modules.contains(.aide), r)
        }
    }

    func testChaqueEcranRelieALAideExiste() {
        XCTAssertEqual(RegistreModules.declarations.filter { Aide.ecranWeb($0.module.id) != nil }.count, 38, "un nom d'écran a changé")
        XCTAssertNil(Aide.ecranWeb("inconnu"))
    }

    func testRechercheEncodeeEtBornee() {
        XCTAssertEqual(Aide.chemin(" où payer ? "), "/aide/recherche?q=o%C3%B9%20payer%20%3F")
        XCTAssertEqual(Aide.chemin("", ecran: "/web/appel"), "/aide/recherche?ecran=%2Fweb%2Fappel")
        XCTAssertEqual(Aide.chemin(String(repeating: "x", count: 500)).count, "/aide/recherche?q=".count + 200)
    }

    func testEtatsDitsEnClair() {
        let i = IncidentService(id: "i", titre: "Panne", composant: "avis_absence", gravite: "panne", debutLe: "2027-01-11T08:10:00Z", finLe: "2027-01-11T08:40:00Z", compteRendu: nil, points: nil)
        XCTAssertEqual(Aide.detail(i), "Panne · Avis d'absence · depuis le 11/01/2027 à 09:10, rétabli le 11/01/2027 à 09:40")
        XCTAssertNil(Aide.avis(nil))
        XCTAssertNil(Aide.avis(AvisNonPartis(total: 0, eleves: nil)))
        XCTAssertEqual(Aide.avis(AvisNonPartis(total: 1, eleves: nil)), "1 avis d'absence n'est pas parti aujourd'hui : appelez la famille.")
        XCTAssertEqual(Aide.avancement([FicheAide(code: "a", lue: true), FicheAide(code: "b")]), "1 sur 2 lues")
        XCTAssertEqual(Aide.codeNouveaute("2026.12"), "nouveautes.2026.12")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("aide", cas: [
            "aide": {
                let a = try await $0.aide()
                XCTAssertEqual(a.parcours?.map(\.lue), [true, false])
                XCTAssertEqual(a.nouveautes?.first?.version, "2026.12")
            },
            "recherche": {
                let l = try await $0.chercherAide("justifier")
                XCTAssertEqual(l.first?.code, "justifier")
            },
            "suivi": { try await $0.marquerAide("appel") },
            "etat_service": {
                let e = try await $0.etatService()
                XCTAssertEqual(Aide.composant(e.enCours?.first?.composant), "Courriels")
                XCTAssertEqual(e.avis?.eleves?.first?.classe, "5e B")
                XCTAssertEqual(e.peutAlerter, true)
                XCTAssertNotNil(e.passes?.first?.compteRendu)
            },
            "etat_service_alerte": { try await $0.reglerAlerteService(true) },
        ])
    }
}
