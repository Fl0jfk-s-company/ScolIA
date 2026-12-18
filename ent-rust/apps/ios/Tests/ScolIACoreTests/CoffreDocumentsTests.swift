import XCTest
@testable import ScolIACore

/// Coffre de documents de la famille (socle 7), miroir de `CoffreDocumentsTest.kt`.
final class CoffreDocumentsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let paris = TimeZone(identifier: "Europe/Paris")!

    let json = """
    [{"mise_a_disposition_id":"m1","document_id":"d1","nature_code":"eleve.bulletin","titre":"Bulletin du 1er trimestre","numero_affiche":"B-2026-004","eleve_id":"e1","sensibilite":"c2","depuis":"2026-12-10T10:00:00Z","premiere_ouverture_le":"2026-12-11T08:00:00Z","numero_version":1,"champ_futur":1},
     {"mise_a_disposition_id":"m2","document_id":"d2","nature_code":"inscriptions.contrat","titre":"Contrat de scolarisation","eleve_id":null,"sensibilite":"c1","depuis":"2026-12-05T10:00:00Z","premiere_ouverture_le":null,"numero_version":2},
     {"mise_a_disposition_id":"m3","document_id":"d3","titre":"Attestation","depuis":"2026-12-12T10:00:00Z"}]
    """

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.documents))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.documents))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.documents))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testDecodeOrdonneEtLibelle() async throws {
        let s = FauxServeur(["GET /documents/coffre": (200, json)])
        let l = try await client(s).coffre()
        XCTAssertEqual(l.count, 3)
        XCTAssertEqual(CoffreDocuments.ordonner(l).map(\.miseADispositionId), ["m3", "m2", "m1"])
        XCTAssertEqual(CoffreDocuments.aOuvrir(l), 2)
        XCTAssertEqual(CoffreDocuments.titre(l[0]), "Bulletin du 1er trimestre (n° B-2026-004)")
        XCTAssertEqual(CoffreDocuments.detail(l[0], fuseau: paris), "Reçu le 10/12/2026")
        XCTAssertEqual(CoffreDocuments.detail(l[1], fuseau: paris), "Nouveau · Reçu le 05/12/2026")
    }

    func testOuvrirRendLesOctets() async throws {
        let pdf = "%PDF-1.7\n\u{0}".data(using: .isoLatin1)!
        let s = FauxServeur(["GET /documents/coffre/m1/fichier": (200, String(data: pdf, encoding: .isoLatin1)!)])
        let o = try await client(s).ouvrirDocument("m1")
        XCTAssertTrue(CoffreDocuments.estPdf(o))
        XCTAssertNil(s.recues[0].entetes["Idempotency-Key"])
        XCTAssertEqual(s.recues[0].entetes["Authorization"], "Bearer jeton")
    }

    func testUnContenuQuiNEstPasUnPdfNEstPasAffiche() {
        XCTAssertFalse(CoffreDocuments.estPdf(Data("<html>".utf8)))
        XCTAssertFalse(CoffreDocuments.estPdf(Data()))
    }

    func testDocumentIntrouvableResteNeutre() async {
        let s = FauxServeur(["GET /documents/coffre/m9/fichier": (404, "introuvable")])
        do { _ = try await client(s).ouvrirDocument("m9"); XCTFail() } catch ErreurApi.introuvable {} catch { XCTFail("\(error)") }
    }
}
