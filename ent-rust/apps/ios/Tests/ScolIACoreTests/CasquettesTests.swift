import XCTest
@testable import ScolIACore

/// Changer d'espace dans la même session (personnels, socle 6, P12) : miroir de `CasquettesTest.kt`.
final class CasquettesTests: XCTestCase {
    private let prof = Casquette(code: "principale", libelle: "Espace professeur", active: true)
    private let parent = Casquette(code: "parent", libelle: "Espace parent")

    func testSeulsLesAutresEspacesSeProposent() {
        XCTAssertEqual(Casquettes.autres(CasquettesSession(casquettes: [prof, parent])), [parent])
        XCTAssertTrue(Casquettes.autres(CasquettesSession(casquettes: [prof])).isEmpty)
        XCTAssertTrue(Casquettes.autres(CasquettesSession()).isEmpty)
        XCTAssertEqual(Casquettes.action(parent), "Passer dans : Espace parent")
    }

    func testContrat() async throws {
        try await ContratModule.verifier("casquettes", cas: [
            "casquettes": { c in let s = try await c.casquettes(); XCTAssertEqual(Casquettes.autres(s).count, 1) },
            "basculer": { c in let s = try await c.basculerCasquette("parent"); XCTAssertEqual(s.casquettes.first { $0.active }?.code, "parent") },
        ])
    }
}
