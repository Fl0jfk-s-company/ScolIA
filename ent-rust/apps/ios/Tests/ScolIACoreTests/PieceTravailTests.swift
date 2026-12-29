import XCTest
@testable import ScolIACore

/// Pièces jointes au cahier de textes (L31 ET8) : miroir de `PieceTravailTest.kt`.
final class PieceTravailTests: XCTestCase {
    func testAgendaAvecPieceEtLectureParLienCourt() async throws {
        let s = FauxServeur([
            "POST /cahier/pieces/p1/lien": (200, #"{"url":"/fichiers/jeton","expires_at":1}"#),
            "GET /fichiers/jeton": (200, "abc"),
            "GET /cahier/agenda?du=2027-01-01&au=2027-01-14": (200, #"""
            [{"travail":{"id":"t1","pour_le":"2027-01-05","pieces":[{"id":"p1","genre":"ressource","nom":"fiche.pdf","mime_type":"application/pdf","taille_octets":12,"created_at":"2027-01-01T08:00:00Z"}]},"fait":false,"vu":false,"remise":null}]
            """#),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
        let octets = try await c.octetsPieceTravail("p1")
        XCTAssertEqual(octets.count, 3)
        let l = try await c.travauxAFaire(du: "2027-01-01", au: "2027-01-14", eleveId: nil)
        XCTAssertEqual(l.first?.travail.pieces.map(\.nom), ["fiche.pdf"])
    }
}
