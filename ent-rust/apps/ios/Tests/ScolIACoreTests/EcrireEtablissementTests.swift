import XCTest
@testable import ScolIACore

/// Écrire à un service de l'établissement (famille, élève) : miroir de `EcrireEtablissementTest.kt`.
final class EcrireEtablissementTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let boites = #"[{"boite_id":"b2","libelle":"Secrétariat","delai_vise_jours":1,"message_accueil":null,"ouverte_maintenant":true,"horaires":[],"bandeau_urgence":""},{"boite_id":"b1","libelle":"Vie scolaire","delai_vise_jours":3,"message_accueil":"Bonjour","ouverte_maintenant":false,"horaires":[{"jour_iso":1,"debut":"08:00:00","fin":"17:00:00"}],"bandeau_urgence":"15"}]"#

    func testLectureTriEtLibelles() async throws {
        let s = FauxServeur(["GET /messagerie/eleves/e1/boites": (200, boites)])
        let l = EcrireEtablissement.trier(try await client(s).boitesEcrivables("e1"))
        XCTAssertEqual(l.map(\.libelle), ["Secrétariat", "Vie scolaire"])
        XCTAssertEqual(EcrireEtablissement.detail(l[0]), "réponse visée sous 1 jour")
        XCTAssertEqual(EcrireEtablissement.detail(l[1]), "réponse visée sous 3 jours · fermé en ce moment")
        XCTAssertEqual(EcrireEtablissement.horaire(l[1].horaires[0]), "lundi 08h00–17h00")
    }

    func testValidationEtNettoyage() {
        XCTAssertEqual(EcrireEtablissement.erreur(sujet: "  ", message: "x"), "Donnez un objet à votre message.")
        XCTAssertEqual(EcrireEtablissement.erreur(sujet: "Objet", message: " \n"), "Écrivez votre message.")
        XCTAssertEqual(EcrireEtablissement.erreur(sujet: String(repeating: "a", count: 201), message: "x"), "Objet de 200 caractères au plus.")
        XCTAssertEqual(EcrireEtablissement.erreur(sujet: "Objet", message: String(repeating: "a", count: 20_001)), "Message de 20000 caractères au plus.")
        XCTAssertNil(EcrireEtablissement.erreur(sujet: "Objet", message: "Bonjour"))
        XCTAssertEqual(EcrireEtablissement.corps(eleveId: "e1", sujet: " Objet ", message: "a\r\nb\r"),
                       NouveauMessageBoite(eleveId: "e1", sujet: "Objet", corps: "a\nb"))
    }

    func testEcrireEnvoieLeBonCorpsEtLaReponseAuto() async throws {
        let s = FauxServeur(["POST /messagerie/boites/b1/fils": (201, #"{"fil_id":"f1","message_id":"m1","reponse_auto":"Fermé.","urgence":false}"#)])
        let c = EcrireEtablissement.corps(eleveId: "e1", sujet: "Absence", message: "Léa sera absente")
        let r = try await client(s).ecrireABoite("b1", c, cle: "k1")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"corps":"Léa sera absente","eleve_id":"e1","sujet":"Absence"}"#)
        XCTAssertEqual(EcrireEtablissement.libelleEnvoye(r), "Message envoyé. Fermé.")
        XCTAssertEqual(EcrireEtablissement.libelleEnvoye(OuvertureBoite(filId: "f1")), "Message envoyé.")
    }

    func testIntentionSuitLeTexteEtLaFamille() {
        let a = EcrireEtablissement.corps(eleveId: "e1", sujet: "Objet", message: "Un")
        let b = EcrireEtablissement.corps(eleveId: "e1", sujet: "Objet", message: "Deux")
        XCTAssertNotEqual(EcrireEtablissement.intention("b1", a), EcrireEtablissement.intention("b1", b))
        XCTAssertTrue(EcrireEtablissement.intention("b1", a).hasPrefix(EcrireEtablissement.famille("b1", "e1")))
    }

    func testLeModuleSeMontreAuxFamillesEtAuxEleves() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.ecrireEtablissement))
        XCTAssertTrue(Capacites.espace(me: me("eleve"), droits: []).contient(.ecrireEtablissement))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.ecrireEtablissement))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("ecrire_etablissement", cas: [
            "boites": { _ = try await $0.boitesEcrivables("e1") },
            "ecrire": { _ = try await $0.ecrireABoite("b1", NouveauMessageBoite(eleveId: "e1", sujet: "Objet", corps: "Bonjour")) },
        ])
    }
}
