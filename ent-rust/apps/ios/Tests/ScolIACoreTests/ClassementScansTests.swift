import XCTest
@testable import ScolIACore

/// Documents, classement des scans (socle 7, L5 D11) : miroir de `ClassementScansTest.kt`, sur les fixtures `contrat/mobile/classement_scans/`.
final class ClassementScansTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let eleves = [
        EleveLigne(id: "e1", prenom: "Nora", nom: "Durand"),
        EleveLigne(id: "e2", prenom: "Éloïse", nom: "Le Gall"),
        EleveLigne(id: "e3", prenom: "Léo", nom: "Martin"),
        EleveLigne(id: "e4", prenom: "Léa", nom: "Martin"),
    ]

    func ctx(_ profil: Profil, _ actions: [String] = []) -> ContexteModule {
        ContexteModule(profil: profil, droits: actions.map { Droit(action: $0, portee: "etablissement") }, enseigne: false, dejaVisibles: [])
    }

    func testVisibleAvecLeDroitDeDeposer() {
        XCTAssertTrue(ClassementScans.declaration.visiblePour(ctx(.personnel, ["documents.deposer"])))
        XCTAssertFalse(ClassementScans.declaration.visiblePour(ctx(.personnel)))
        XCTAssertFalse(ClassementScans.declaration.visiblePour(ctx(.famille, ["documents.deposer"])))
        XCTAssertFalse(ClassementScans.declaration.visiblePour(ctx(.eleve, ["documents.deposer"])))
        XCTAssertEqual(Module.classementScans.ordre, 218)
    }

    func testUnSeulEleveReconnuSinonRien() {
        XCTAssertEqual(ClassementScans.proposer("assurance_DURAND-nora 2026.pdf", parmi: eleves)?.id, "e1")
        XCTAssertEqual(ClassementScans.proposer("Eloise Le Gall.jpg", parmi: eleves)?.id, "e2")
        XCTAssertNil(ClassementScans.proposer("martin.pdf", parmi: eleves))
        XCTAssertNil(ClassementScans.proposer("martin_lea_et_leo.pdf", parmi: eleves))
        XCTAssertNil(ClassementScans.proposer("scan0001.pdf", parmi: eleves))
        XCTAssertEqual(ClassementScans.termesDeRecherche("assurance_DURAND-nora 2026.pdf").sorted(), ["assurance", "durand", "nora"])
    }

    func testTypesEtValidation() {
        XCTAssertEqual(ClassementScans.typeMime("a.PDF"), "application/pdf")
        XCTAssertEqual(ClassementScans.typeMime("a.png"), "image/png")
        XCTAssertEqual(ClassementScans.typeMime("sans_extension", fourni: "image/jpeg"), "image/jpeg")
        XCTAssertNil(ClassementScans.typeMime("a.docx", fourni: "application/msword"))
        XCTAssertEqual(ClassementScans.erreurFichier(type: nil, octets: 10), "Fichier non accepté (PDF, JPEG ou PNG).")
        XCTAssertEqual(ClassementScans.erreurFichier(type: "application/pdf", octets: 0), "Fichier vide.")
        XCTAssertTrue(ClassementScans.erreurFichier(type: "application/pdf", octets: ClassementScans.octetsMax + 1)?.contains("web") ?? false)
        XCTAssertNil(ClassementScans.erreurFichier(type: "application/pdf", octets: 1000))
        XCTAssertEqual(ClassementScans.titre(intitule: "  ", fichier: "a.pdf"), "Pièce numérisée : a.pdf")
        XCTAssertEqual(ClassementScans.titre(intitule: String(repeating: "x", count: 300), fichier: "a.pdf").count, 200)
        XCTAssertEqual(ClassementScans.etat(eleve: nil, propose: false, erreur: nil), "Élève à choisir")
        XCTAssertEqual(ClassementScans.etat(eleve: eleves[0], propose: true, erreur: nil), "Proposé, à vérifier")
        XCTAssertEqual(ClassementScans.etat(eleve: eleves[0], propose: false, erreur: nil), "Prêt à ranger")
        XCTAssertEqual(ClassementScans.phraseBilan(rangees: 2, refusees: 1), "2 scans rangés, 1 refusé(s) : la raison est indiquée sur chaque ligne.")
        XCTAssertEqual(ClassementScans.phraseBilan(rangees: 0, refusees: 0), "Aucun scan rangé.")
    }

    func testDepotEnvoieLeCorpsAttendu() async throws {
        let s = FauxServeur(["POST /eleves/e1/documents": (201, #"{"id":"d1","eleve_id":"e1","titre":"t","tiroir":"scolaire","confidentialite":"standard","source":"upload","code":null,"accessible":true}"#)])
        let corps = ClassementScans.corps(intitule: "Bulletin", fichier: "b.pdf", tiroir: "scolaire", type: "application/pdf", octets: Data([1, 2, 3]))
        let r = try await client(s).rangerScan("e1", corps, cle: "k1")
        XCTAssertEqual(r.id, "d1")
        let q = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(q.entetes["Idempotency-Key"], "k1")
        let c = try XCTUnwrap(try JSONSerialization.jsonObject(with: q.corps ?? Data()) as? [String: Any])
        XCTAssertEqual(c["tiroir"] as? String, "scolaire")
        XCTAssertEqual(c["confidentialite"] as? String, "standard")
        XCTAssertEqual(c["mime_type"] as? String, "application/pdf")
        XCTAssertEqual(c["contenu_base64"] as? String, "AQID")
        XCTAssertEqual(c["titre"] as? String, "Bulletin : b.pdf")
    }

    func testCandidatsReunisSansDoublon() async throws {
        let liste = #"{"eleves":[{"id":"e1","prenom":"Nora","nom":"Durand","statut":"actif"}],"total":1,"decalage":0,"limite":50}"#
        let vide = #"{"eleves":[],"total":0,"decalage":0,"limite":50}"#
        let s = FauxServeur([
            "GET /eleves/liste?q=durand&limite=50&decalage=0": (200, liste),
            "GET /eleves/liste?q=assurance&limite=50&decalage=0": (200, vide),
            "GET /eleves/liste?q=nora&limite=50&decalage=0": (200, liste),
        ])
        let c = try await client(s).candidatsScan("assurance_durand_nora.pdf")
        XCTAssertEqual(c.map(\.id), ["e1"])
    }

    func testFixtureDuContratDecodeeParLeVraiClient() async throws {
        try await ContratModule.verifier("classement_scans", cas: [
            "ranger": { _ = try await $0.rangerScan("e1", ClassementScans.corps(intitule: "Pièce numérisée", fichier: "assurance_durand_nora.pdf", tiroir: "administratif", type: "application/pdf", octets: Data([37, 80, 68, 70]))) },
        ])
    }
}
