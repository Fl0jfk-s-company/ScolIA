import XCTest
@testable import ScolIACore

/// Réunion des parents, AST préparée (famille), état « bloqué » et pièce d'identité vue (encadrement).
final class VoyagesTerrainTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func testLaReunionDesParentsSeLitAvecLaMentionDeDateModifiee() {
        XCTAssertNil(VoyagesGestes.libelleReunion(nil))
        let r = ReunionSortie(planifieeLe: "2027-01-14T17:30:00Z", lieu: "Salle 3", deplacee: true)
        let t = VoyagesGestes.libelleReunion(r) ?? ""
        XCTAssertTrue(t.hasPrefix("Réunion d'information des parents : 14/01/2027"))
        XCTAssertTrue(t.contains("Salle 3"))
        XCTAssertTrue(t.hasSuffix(" (date modifiée)"))
    }

    func testLAstSeTelechargeSurLaRouteFamilleEtLaPieceVueNEnvoieQueLeType() async throws {
        let s = FauxServeur([
            "GET /voyages/famille/s1/participants/p1/ast": (200, "%PDF-1.7"),
            "POST /voyages/s1/participants/p1/pieces-vues": (201, #"{"copie_autorisee":false,"pieces":[]}"#),
        ])
        let c = client(s)
        let pdf = try await c.astEnfantSortie("s1", participant: "p1")
        XCTAssertTrue(pdf.starts(with: Array("%PDF".utf8)))
        try await c.noterPieceVue("s1", participant: "p1", type: "cni")
        let corps = try XCTUnwrap(s.recues.last?.corps)
        XCTAssertEqual(String(data: corps, encoding: .utf8), #"{"type_piece":"cni"}"#)
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("voyages_terrain", cas: [
            "page_famille": { _ = try await $0.pageSortieFamille("s1") },
            "participants": { _ = try await $0.participantsVoyage("s1") },
            "piece_vue": { try await $0.noterPieceVue("s1", participant: "p1", type: "cni") },
        ])
    }
}
