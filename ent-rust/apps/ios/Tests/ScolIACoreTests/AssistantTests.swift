import XCTest
@testable import ScolIACore

/// Assistant, questions sur les documents de l'établissement (socle 30), miroir de `AssistantTest.kt`.
final class AssistantTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let reponse = #"{"reponse":"Les téléphones sont interdits dans la cour (Règlement intérieur).","sources":[{"id":"d1","titre":"Règlement intérieur","extrait":"… téléphones portables interdits …"}],"mention":"Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser."}"#
    let sansModele = #"{"reponse":null,"sources":[{"id":"d1","titre":"Règlement","extrait":"x"},{"id":"d2","titre":"Charte","extrait":""}],"mention":""}"#
    let vide = #"{"reponse":null,"sources":[],"mention":"m"}"#

    func testModulePourLePersonnelAutoriseSeulement() {
        let droits = [Droit(action: "ia.utiliser", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: droits).contient(.assistant))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.assistant))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "ia.utiliser", portee: "mes_classes")]).contient(.assistant))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: droits).contient(.assistant))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: droits).contient(.assistant))
    }

    func testQuestionControleeAvantEnvoi() {
        XCTAssertEqual(Assistant.erreur("  \n "), "Posez votre question en quelques mots.")
        XCTAssertNil(Assistant.erreur("Horaires du CDI ?"))
        XCTAssertNil(Assistant.erreur(String(repeating: "é", count: Assistant.maxQuestion)))
        XCTAssertEqual(Assistant.erreur(String(repeating: "a", count: Assistant.maxQuestion + 1)), "Question de 500 caractères au plus.")
    }

    func testQuestionEnvoyeeNetteEtReponseAvecSources() async throws {
        let s = FauxServeur(["POST /ia/documents/question": (200, reponse)])
        let r = try await client(s).questionDocuments(Assistant.corps("  Téléphones en cour ? \r\n"))
        let j = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: String]
        XCTAssertEqual(Set(j.keys), ["question"])
        XCTAssertEqual(j["question"], "Téléphones en cour ?")
        XCTAssertTrue(Assistant.texteReponse(r).hasPrefix("Les téléphones"))
        XCTAssertEqual(r.sources.count, 1)
        XCTAssertEqual(Assistant.resume(r), "1 document trouvé.")
        let (t, e) = Assistant.lignesSource(r.sources[0])
        XCTAssertEqual(t, "Règlement intérieur")
        XCTAssertEqual(e, "… téléphones portables interdits …")
    }

    func testSansModeleLesSourcesSeulesEtLaMentionParDefaut() async throws {
        let s = FauxServeur(["POST /ia/documents/rechercher": (200, sansModele)])
        let r = try await client(s).rechercherDocuments(Assistant.corps("règlement"))
        XCTAssertNil(r.reponse)
        XCTAssertEqual(Assistant.texteReponse(r), Assistant.sourcesSeules)
        XCTAssertEqual(Assistant.mention(r), Assistant.mentionParDefaut)
        XCTAssertEqual(Assistant.resume(r), "2 documents trouvés.")
    }

    func testRienTrouveAucuneReponseInventee() async throws {
        let s = FauxServeur(["POST /ia/documents/question": (200, vide)])
        let r = try await client(s).questionDocuments(Assistant.corps("question sans réponse"))
        XCTAssertEqual(Assistant.texteReponse(r), Assistant.aucuneSource)
        XCTAssertEqual(Assistant.resume(r), "Aucun document ne correspond.")
        XCTAssertTrue("/ia/documents/question".hasPrefix(Assistant.prefixeChemins))
    }

    func testRefusDuServeurRemonteEnErreur() async {
        let s = FauxServeur(["POST /ia/documents/question": (403, #"{"error":"refus"}"#)])
        do {
            _ = try await client(s).questionDocuments(Assistant.corps("q"))
            XCTFail("un refus doit lever une erreur")
        } catch {}
    }
}
