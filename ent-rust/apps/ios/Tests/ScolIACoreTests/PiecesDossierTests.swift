import XCTest
@testable import ScolIACore

/// Pièces demandées à la famille (socle 7, lot D5), miroir de `PiecesDossierTest.kt`.
final class PiecesDossierTests: XCTestCase {
    let json = """
    [{"prenom":"Léa","lignes":[{"demande_id":"d1","type_code":"identite","libelle":"Pièce d'identité","obligatoire":true,"echeance":"2027-01-15","motif":"Sortie","etat":"refusee","refus_motif":"Illisible","conseil":""}]}]
    """

    func testDecodeEtLibelle() async throws {
        let s = FauxServeur(["GET /documents/pieces/mes-demandes": (200, json)])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let l = try await c.mesPiecesDossier()
        let p = l[0].lignes[0]
        XCTAssertEqual(l[0].prenom, "Léa")
        XCTAssertEqual(PiecesDossier.etat(p), "Refusée : Illisible")
        XCTAssertEqual(PiecesDossier.echeance(p), "Pour le 15/01/2027")
        XCTAssertTrue(PiecesDossier.aDeposer(p))
    }

    func testRienAEnvoyerSansPhoto() {
        XCTAssertNil(PiecesDossier.corps([]))
        XCTAssertNil(PiecesDossier.corps([Data()]))
        XCTAssertNil(PiecesDossier.corps(Array(repeating: Data([1]), count: PiecesDossier.photosMax + 1)))
        XCTAssertEqual(PiecesDossier.corps([Data([1, 2])]), ["AQI="])
    }
}
