import XCTest
@testable import ScolIACore

/// Nouveau message d'une famille ou d'un élève, et pièces jointes reçues, miroir de `MessagerieFamilleTest.kt`.
final class MessagerieFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func testSeulsFamilleEtEleveEcriventIci() {
        XCTAssertTrue(MessagerieFamille.peutEcrire(.famille))
        XCTAssertTrue(MessagerieFamille.peutEcrire(.eleve))
        XCTAssertFalse(MessagerieFamille.peutEcrire(.personnel))
    }

    func testEnfantsOuvertsALaMessagerie() async throws {
        let s = FauxServeur(["GET /famille/enfants?pour=messagerie": (200, #"[{"id":"e1","nom":"Potter","prenom":"Harry","peut_voir_notes":false,"peut_voir_vs":false,"peut_justifier_absence":false}]"#)])
        let enfants = try await client(s).enfantsMessagerie()
        XCTAssertEqual(enfants.map(\.id), ["e1"])
    }

    func testPieceLueParLaRouteDuWeb() async throws {
        let s = FauxServeur(["GET /messages/pieces/p1": (200, "abc")])
        let d = try await client(s).octetsPieceMessage("p1")
        XCTAssertEqual(d, Data("abc".utf8))
    }

    func testGenreEtTaille() {
        XCTAssertEqual(PiecesMessage.genre("application/pdf"), .pdf)
        XCTAssertEqual(PiecesMessage.genre(" IMAGE/PNG "), .image)
        XCTAssertEqual(PiecesMessage.genre("text/plain"), .texte)
        XCTAssertEqual(PiecesMessage.genre("text/html"), .autre)
        XCTAssertEqual(PiecesMessage.taille(512), "512 o")
        XCTAssertEqual(PiecesMessage.taille(204_800), "200 Ko")
    }
}
