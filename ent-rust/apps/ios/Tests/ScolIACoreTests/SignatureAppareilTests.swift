import XCTest
@testable import ScolIACore

/// Signataire factice : garde les demandes ; signature = octets fixes.
final class FauxSignataire: SignataireAppareil, @unchecked Sendable {
    var presences: [Bool] = []
    var messages: [Data] = []
    var refuse = false
    func clePublique() -> String? { "cle" }
    func creerCle() throws -> String { "AQID" }
    func signer(_ message: Data, presence: Bool) async -> Data? {
        presences.append(presence); messages.append(message)
        return refuse ? nil : Data([1, 2, 3])
    }
    func effacer() {}
}

final class SignatureAppareilTests: XCTestCase {
    func testSha256VecteursConnus() {
        XCTAssertEqual(Sha256.hex(Data()), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        XCTAssertEqual(Sha256.hex(Data("abc".utf8)), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        // Plus d'un bloc de 64 octets.
        XCTAssertEqual(Sha256.hex(Data("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".utf8)),
                       "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1")
    }

    func testGestesSensiblesCommeLeServeur() {
        let e = SignatureAppareil.estGesteSensible
        XCTAssertTrue(e("POST", "/comptabilite/achats/lots/abc/valider"))
        XCTAssertTrue(e("post", "/paiements/mandats/abc/revocation?x=1"))
        XCTAssertTrue(e("POST", "/paie/periodes/x/arreter"))
        XCTAssertTrue(e("POST", "/rh/salaries/s1/iban"))
        XCTAssertTrue(e("POST", "/comptabilite/fournisseurs/f1/iban"))
        XCTAssertFalse(e("GET", "/paiements/mandats/abc"))
        XCTAssertFalse(e("POST", "/messages"))
        XCTAssertFalse(e("POST", "/comptabilite/achats/lots/abc/autre"))
    }

    func testMessageAuFormatDuServeur() {
        let m = SignatureAppareil.message(methode: "post", cheminEtRequete: "/x?a=1", corps: Data(), cleIdempotence: nil,
                                          instant: 1_800_000_000, presence: true)
        XCTAssertEqual(String(decoding: m, as: UTF8.self),
                       "SCOLIA-SIG-1\nPOST\n/x?a=1\ne3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\n-\n1800000000\n1")
    }

    func testEnTete() {
        XCTAssertEqual(SignatureAppareil.valeurEnTete(instant: 5, presence: false, signature: Data([0xfb, 0xff, 0xfe])), "v1; t=5; p=0; s=-__-")
    }

    func testGesteSensibleSigneAvecPresence() async throws {
        let sig = FauxSignataire()
        let serveur = FauxServeur(["POST /comptabilite/achats/lots/l1/valider": (200, "{}")])
        let client = ApiClient(baseURL: FauxServeur.base, transport: serveur, jeton: { "jeton" }, nouvelleCle: { "cle-1" },
                               signataire: sig, maintenantS: { 1_800_000_000 })
        _ = try await client.envoyer("POST", "/comptabilite/achats/lots/l1/valider", corps: Data(#"{"a":1}"#.utf8))
        let e = try XCTUnwrap(serveur.recues.first?.entetes[SignatureAppareil.enTete])
        XCTAssertTrue(e.hasPrefix("v1; t=1800000000; p=1; s="))
        XCTAssertEqual(sig.presences, [true])
        let attendu = SignatureAppareil.message(methode: "POST", cheminEtRequete: "/comptabilite/achats/lots/l1/valider",
                                                corps: Data(#"{"a":1}"#.utf8), cleIdempotence: "cle-1", instant: 1_800_000_000, presence: true)
        XCTAssertEqual(sig.messages, [attendu])
    }

    func testEcritureOrdinaireNonSignee() async throws {
        let sig = FauxSignataire()
        let serveur = FauxServeur(["POST /messages": (200, "{}")])
        let client = ApiClient(baseURL: FauxServeur.base, transport: serveur, jeton: { "jeton" }, signataire: sig)
        _ = try await client.envoyer("POST", "/messages", corps: Data("{}".utf8))
        XCTAssertNil(serveur.recues.first?.entetes[SignatureAppareil.enTete])
        XCTAssertTrue(sig.presences.isEmpty)
    }

    func testTitulaireQuiRefuseAucuneSignatureEnvoyee() async {
        let sig = FauxSignataire(); sig.refuse = true
        let serveur = FauxServeur(["POST /paiements/mandats/m1/revocation": (403, "{}")])
        let client = ApiClient(baseURL: FauxServeur.base, transport: serveur, jeton: { "jeton" }, signataire: sig)
        _ = try? await client.envoyer("POST", "/paiements/mandats/m1/revocation", corps: Data("{}".utf8))
        XCTAssertNil(serveur.recues.first?.entetes[SignatureAppareil.enTete])
    }

    func testEnrolementSigneSansPresence() async throws {
        let sig = FauxSignataire()
        let serveur = FauxServeur(["POST /mobile/appareils": (201, "{}")])
        let client = ApiClient(baseURL: FauxServeur.base, transport: serveur, jeton: { "jeton" }, signataire: sig,
                               maintenantS: { 1_800_000_000 })
        try await client.enrolerAppareil(nom: "iPhone", plateforme: "ios")
        let e = try XCTUnwrap(serveur.recues.first?.entetes[SignatureAppareil.enTete])
        XCTAssertTrue(e.contains("; p=0; "))
        XCTAssertEqual(sig.presences, [false])
        XCTAssertTrue(String(decoding: serveur.recues[0].corps ?? Data(), as: UTF8.self).contains("\"cle_publique\":\"cle\""))
    }
}
