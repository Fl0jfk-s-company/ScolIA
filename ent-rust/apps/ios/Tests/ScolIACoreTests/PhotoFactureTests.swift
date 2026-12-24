import XCTest
@testable import ScolIACore

/// Photo de facture, mobile (socle 48, CG-M1) : miroir de `PhotoFactureTest.kt`.
final class PhotoFactureTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func testLeDepotEnvoieLaPhotoEnBase64AvecLeCanalMobile() async throws {
        let s = FauxServeur(["POST /comptabilite/pieces": (201, #"{"id":"p1","numero":"PE-1","etat":"a_valider","alertes":0}"#)])
        let corps = try XCTUnwrap(PhotoFacture.corps(nom: "photo.jpg", octets: Data([1, 2, 3]), typePiece: "facture"))
        let p = try await client(s).deposerPieceFacture(corps, cle: "k1")
        XCTAssertEqual(p.numero, "PE-1")
        let envoye = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(envoye.contains(#""canal":"mobile""#))
        XCTAssertTrue(envoye.contains(#""contenu_base64":"AQID""#))
    }

    func testLesLimites() {
        XCTAssertNil(PhotoFacture.corps(nom: "a.jpg", octets: Data(), typePiece: "facture"))
        XCTAssertNil(PhotoFacture.corps(nom: "a.jpg", octets: Data(count: PhotoFacture.octetsMax + 1), typePiece: "facture"))
        XCTAssertNil(PhotoFacture.corps(nom: "a.jpg", octets: Data([1]), typePiece: "inconnu"))
    }

    func testLesTypesSontCeuxQueLeServeurAccepte() {
        XCTAssertEqual(PhotoFacture.types.map { $0.code }, ["facture", "releve", "autre"])
    }

    func testLaPhotoSeMontreSelonLesDroits() {
        XCTAssertTrue(Capacites.espace(me: me("compta"), droits: [Droit(action: "factures_fournisseurs.deposer", portee: "etablissement")]).contient(.photoFacture))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: [Droit(action: "factures_fournisseurs.valider", portee: "etablissement")]).contient(.photoFacture))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.photoFacture))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("photo_facture", cas: [
            "deposer": { _ = try await $0.deposerPieceFacture(DeposerPieceMobileBody(nom: "p.jpg", contenuBase64: "AQID")) },
        ])
    }
}
