import XCTest
@testable import ScolIACore

/// Règles d'écran du self sans réseau (socle 40, R10). Le serveur reste juge.
final class RestaurationSelfTests: XCTestCase {
    private let hacher: (String) -> String = { $0 }

    private func liste() -> ListeSelf {
        let eleve = EleveSelf(eleveId: "e1", nom: "Potter", prenom: "Harry",
                              empreintes: SelfRestauration.empreintes("etab", "0123456789ABCDEF", hacher: hacher),
                              droits: ["midi": "du", "soir": "rien"])
        return ListeSelf(etablissementId: "etab", jour: "2026-12-14", expireLe: "2026-12-14T23:00:00Z",
                         servirHorsDroit: true, consignes: "disponibles", eleves: [eleve])
    }

    func testCarteReconnueMalgreTiretsEtMinuscules() {
        XCTAssertEqual(SelfRestauration.trouver(liste(), "01234567-89abcdef", hacher: hacher)?.eleveId, "e1")
        XCTAssertNil(SelfRestauration.trouver(liste(), "FFFFFFFFFFFFFFFF", hacher: hacher))
    }

    func testVerdictDuPuisDejaPasse() {
        let l = liste()
        let e = l.eleves[0]
        XCTAssertTrue(SelfRestauration.verdict(l, e, kind: "midi", attente: [], hacher: hacher).vert)
        let g = GesteSelf(id: "g", kind: "midi", a: "2026-12-14T11:00:00Z", badge: "0123456789ABCDEF")
        XCTAssertFalse(SelfRestauration.verdict(l, e, kind: "midi", attente: [g], hacher: hacher).vert)
        XCTAssertFalse(SelfRestauration.verdict(l, e, kind: "soir", attente: [], hacher: hacher).vert)
    }

    func testGestesDePlusDe48HeuresEcartes() {
        let j = JournalSelf()
        j.noter(GesteSelf(id: "a", kind: "midi", a: "2026-12-10T11:00:00Z", badge: "x"))
        j.noter(GesteSelf(id: "b", kind: "midi", a: "2026-12-14T11:00:00Z", badge: "y"))
        XCTAssertEqual(j.purgerAnciens(ISO8601DateFormatter().date(from: "2026-12-14T12:00:00Z")!), 1)
        XCTAssertEqual(j.enAttente().map(\.id), ["b"])
    }
}
