import XCTest
@testable import ScolIACore

/// Signatures de la famille (PAI, carnet) : miroir de `SignaturesFamilleTest.kt`.
final class SignaturesFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let version = VersionDuPai(version: 2, statut: "a_signer", ordonnanceRequise: true, creeLe: "2026-12-01", manquantes: ["medecin", "titulaire"],
                               sorties: "sans_nuitee", empreinte: "emp-2", consignes: [ConsigneDuPai(code: "ascenseur", libelle: "Ascenseur")])

    func pai(_ lecture: String) -> PaiDeLEleve { PaiDeLEleve(id: "p1", eleveId: "e1", etat: "a_signer", lecture: lecture, versions: [version]) }

    func testPartieASignerSelonLaLecture() {
        XCTAssertEqual(SignaturesFamille.partieASigner(pai("titulaire"), version), "titulaire")
        XCTAssertNil(SignaturesFamille.partieASigner(pai("cercle"), version))
        XCTAssertNil(SignaturesFamille.partieASigner(pai("eleve"), version))
        XCTAssertEqual(SignaturesFamille.partieASigner(pai("eleve"), VersionDuPai(version: 2, statut: "a_signer", manquantes: ["eleve"], empreinte: "e")), "eleve")
        XCTAssertNil(SignaturesFamille.partieASigner(pai("titulaire"), VersionDuPai(version: 2, statut: "en_vigueur", manquantes: ["titulaire"], empreinte: "e")))
        XCTAssertNil(SignaturesFamille.partieASigner(pai("titulaire"), VersionDuPai(version: 2, statut: "a_signer", manquantes: ["titulaire"])))
    }

    func testResumeEtIntentions() {
        XCTAssertEqual(SignaturesFamille.resume(version), ["Sorties sans nuitée", "Ordonnance requise", "Ascenseur"])
        XCTAssertEqual(SignaturesFamille.intentionPai(pai("titulaire"), version, "titulaire"), "pai-signature:p1:v2:titulaire")
        XCTAssertTrue(SignaturesFamille.intentionPai(pai("titulaire"), version, "titulaire").hasPrefix(SignaturesFamille.famillePai(pai("titulaire"))))
        XCTAssertEqual(SignaturesFamille.intentionCarnet("c1"), "carnet-signature:c1")
    }

    func testSignerLePaiEnvoieVersionEmpreinteEtPartie() async throws {
        let s = FauxServeur(["POST /sante/pai-v2/p1/signatures": (200, #"{"id":"p1","etat":"a_signer","versions":[]}"#)])
        let r = try await client(s).signerPai(pai("titulaire"), version: version, partie: "titulaire", cle: "k1")
        XCTAssertEqual(r.etat, "a_signer")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"empreinte":"emp-2","partie":"titulaire","version":2}"#)
    }

    func testSignerLeCarnet() async throws {
        let s = FauxServeur(["POST /carnet/c1/signer": (200, #"{"id":"c1","signe_at":"2026-12-25T10:00:00Z","titre":"x"}"#)])
        let r = try await client(s).signerCarnet("c1", cle: "k2")
        XCTAssertEqual(r.signeAt, "2026-12-25T10:00:00Z")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let p = pai("titulaire"), v = version
        try await ContratModule.verifier("signatures_famille", cas: [
            "pai": { _ = try await $0.signerPai(p, version: v, partie: "titulaire") },
            "carnet": { _ = try await $0.signerCarnet("c1") },
        ])
    }
}
