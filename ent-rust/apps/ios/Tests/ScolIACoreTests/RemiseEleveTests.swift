import XCTest
@testable import ScolIACore

/// Accueil et sûreté (socle 14, AC2) : remise d'un élève, miroir de `RemiseEleveTest.kt`.
final class RemiseEleveTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func p(_ id: String, _ nom: String = "Granger") -> PersonneRemise { PersonneRemise(personneId: id, nom: nom, prenom: "Jean", relation: "Père") }

    func testModulePourQuiALeDroitDeRemiseSurLEtablissement() {
        XCTAssertTrue(Capacites.espace(me: me("accueil"), droits: [Droit(action: "accueil.remise", portee: "etablissement")]).contient(.remiseEleve))
        XCTAssertFalse(Capacites.espace(me: me("accueil"), droits: [Droit(action: "accueil.remise", portee: "mes_classes")]).contient(.remiseEleve))
        XCTAssertFalse(Capacites.espace(me: me("accueil"), droits: [Droit(action: "accueil.visiteurs", portee: "etablissement")]).contient(.remiseEleve))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.remiseEleve))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.remiseEleve))
    }

    func testJamaisDeRemiseSansPersonneAutoriseeOuAvecInterdictionSansCible() {
        XCTAssertTrue(RemiseEleve.remisePossible(PersonnesPourRemise(eleveId: "e", jour: "2027-03-08", autorisees: [p("1")])))
        XCTAssertFalse(RemiseEleve.remisePossible(PersonnesPourRemise(eleveId: "e", jour: "2027-03-08", autorisees: [], interdites: [p("2")])))
        XCTAssertFalse(RemiseEleve.remisePossible(PersonnesPourRemise(eleveId: "e", jour: "2027-03-08", autorisees: [p("1")], interdites: [], interdictionSansCible: true)))
        XCTAssertEqual(RemiseEleve.messageBlocage(PersonnesPourRemise(eleveId: "e", jour: "j", autorisees: [p("1")], interdictionSansCible: true)), RemiseEleve.messageSansCible)
        XCTAssertEqual(RemiseEleve.messageBlocage(PersonnesPourRemise(eleveId: "e", jour: "j")), RemiseEleve.messageAucune)
        XCTAssertNil(RemiseEleve.messageBlocage(PersonnesPourRemise(eleveId: "e", jour: "j", autorisees: [p("1")])))
    }

    func testCorpsExigePersonneMotifDeLaListeEtPieceVue() {
        XCTAssertNil(RemiseEleve.corps(eleveId: "e", personneId: nil, motif: "rendez_vous", pieceVue: true))
        XCTAssertNil(RemiseEleve.corps(eleveId: "e", personneId: "p", motif: "inconnu", pieceVue: true))
        XCTAssertNil(RemiseEleve.corps(eleveId: "e", personneId: "p", motif: "rendez_vous", pieceVue: false))
        XCTAssertEqual(RemiseEleve.corps(eleveId: "e", personneId: "p", motif: "rendez_vous", pieceVue: true), RemiseEleveBody(eleveId: "e", personneId: "p", motif: "rendez_vous", pieceVerifiee: true))
    }

    func testRemettreEnvoieLeCorpsEtLaCleEtUnRefusEstUneErreur() async throws {
        let ok = #"{"id":"r1","eleve_id":"e","personne_id":"p","issue":"remis","verdict":"autorisee","relation":"Père","motif":"autre","a":"2027-03-08T14:30:00.5Z"}"#
        let s = FauxServeur(["POST /accueil/remises": (201, ok)])
        _ = try await client(s).remettreEleve(RemiseEleveBody(eleveId: "e", personneId: "p", motif: "autre", pieceVerifiee: true), cle: "k1")
        XCTAssertEqual(s.recues.first?.entetes["Idempotency-Key"], "k1")
        let refus = FauxServeur(["POST /accueil/remises": (403, "remise refusée : ne pas remettre l'élève à cette personne, prévenir la direction")])
        do {
            _ = try await client(refus).remettreEleve(RemiseEleveBody(eleveId: "e", personneId: "p", motif: "autre", pieceVerifiee: true))
            XCTFail("un refus du serveur est une erreur")
        } catch {}
    }

    func testSortieAnticipeeAnnonceeApresLaRemise() {
        XCTAssertTrue(RemiseEleve.infoRemise("Léa", p("1"), "rendez_vous").contains("sortie anticipée"))
        XCTAssertFalse(RemiseEleve.infoRemise("Léa", p("1"), "fin_de_journee").contains("sortie anticipée"))
        XCTAssertNotEqual(RemiseEleve.intention(RemiseEleveBody(eleveId: "e", personneId: "p", motif: "autre", pieceVerifiee: true)), RemiseEleve.intention(RemiseEleveBody(eleveId: "e", personneId: "p", motif: "rendez_vous", pieceVerifiee: true)))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("remise_eleve", cas: [
            "personnes_autorisees": { _ = try await $0.personnesPourRemise("00000000-0000-0000-0000-000000000007") },
            "remettre": { _ = try await $0.remettreEleve(RemiseEleveBody(eleveId: "00000000-0000-0000-0000-000000000007", personneId: "00000000-0000-0000-0000-000000000015", motif: "sortie_anticipee", pieceVerifiee: true)) },
        ])
    }
}
