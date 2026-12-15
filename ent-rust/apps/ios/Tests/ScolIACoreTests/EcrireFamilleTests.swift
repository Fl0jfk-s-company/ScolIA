import XCTest
@testable import ScolIACore

/// Écrire à la famille d'un élève (socle 16), miroir de `EcrireFamilleTest.kt`.
final class EcrireFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let deuxFoyers = """
    {"eleve_id":"e1","decision":{"Permis":"Enseignant"},"destinataire_est_l_eleve":false,"conversations":[
      {"numero":1,"destinataires":[{"nom_affiche":"Mme Durand","lien":"mère","raison":"responsable"},{"nom_affiche":"M. Durand","lien":"père","raison":"responsable"}]},
      {"numero":2,"destinataires":[{"nom_affiche":"Mme Martin","lien":"belle-mère","raison":"responsable"}]}],"exclus":1}
    """
    let refuse = """
    {"eleve_id":"e2","decision":{"Refuse":{"Reglage":"FamillesVersProfesseurs"}},"destinataire_est_l_eleve":false,"conversations":[],"exclus":0}
    """

    func testModulePourLePersonnelQuiPeutEcrireEtChercher() {
        let d = [Droit(action: "messagerie.eleve", portee: "mes_classes"), Droit(action: "eleves.annuaire", portee: "mes_classes")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: d).contient(.ecrireFamille))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: Array(d.prefix(1))).contient(.ecrireFamille))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: Array(d.dropFirst())).contient(.ecrireFamille))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.ecrireFamille))
        XCTAssertEqual(Capacites.espace(me: me("prof"), droits: d).modules.last, .profil)
    }

    func testApercuPermisDeuxFoyers() async throws {
        let s = FauxServeur(["GET /messagerie/eleves/e1/destinataires": (200, deuxFoyers)])
        let a = try await client(s).apercuDestinataires("e1")
        XCTAssertTrue(EcrireFamille.permis(a))
        XCTAssertEqual(EcrireFamille.nbDestinataires(a), 3)
        XCTAssertEqual(EcrireFamille.lignesDestinataires(a), ["Foyer 1 : Mme Durand (mère), M. Durand (père)", "Foyer 2 : Mme Martin (belle-mère)"])
        XCTAssertEqual(EcrireFamille.resume(a, prenomEleve: "Léa"), "2 conversations seront ouvertes, une par foyer.")
        XCTAssertEqual(EcrireFamille.mentionExclus(a), "1 responsable ne recevra pas ce message.")
    }

    func testApercuRefuseNeDonnePasLaCause() async throws {
        let s = FauxServeur(["GET /messagerie/eleves/e2/destinataires": (200, refuse)])
        let a = try await client(s).apercuDestinataires("e2")
        XCTAssertFalse(EcrireFamille.permis(a))
        XCTAssertEqual(EcrireFamille.resume(a, prenomEleve: "Paul"), EcrireFamille.refus)
        XCTAssertNil(EcrireFamille.mentionExclus(a))
    }

    func testSaisieControlee() {
        XCTAssertEqual(EcrireFamille.erreur(" ", "x"), "Donnez un objet à votre message.")
        XCTAssertEqual(EcrireFamille.erreur("Devoir", "  \n"), "Écrivez votre message.")
        XCTAssertTrue(EcrireFamille.erreur(String(repeating: "x", count: 201), "m")!.contains("200"))
        XCTAssertTrue(EcrireFamille.erreur("o", String(repeating: "m", count: 20_001))!.contains("20000"))
        XCTAssertNil(EcrireFamille.erreur("Devoir non rendu", "Bonjour, ..."))
    }

    func testEnvoiPorteLaCleEtLeTexteNet() async throws {
        let rep = #"{"fil":{"id":"f1","eleve_id":"e1","sujet":"Devoir","created_by_user_id":"u","created_at":"2026-12-12T10:00:00Z","last_message_at":"2026-12-12T10:00:00Z","archive":false,"priorite":"normale","nb_non_lus":0},"messages":[],"autres_fils":["f2"]}"#
        let s = FauxServeur(["POST /messages/fils": (201, rep)])
        let corps = EcrireFamille.corps(eleveId: "e1", sujet: " Devoir ", message: " Bonjour \r\n")
        let r = try await client(s).ecrireALaFamille(corps, cle: "k5")
        XCTAssertEqual(EcrireFamille.libelleEnvoye(r), "Votre message est envoyé dans 2 conversations (une par foyer).")
        XCTAssertEqual(s.recues[0].entetes["Idempotency-Key"], "k5")
        let j = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: String]
        XCTAssertEqual(Set(j.keys), ["eleve_id", "sujet", "message"])
        XCTAssertEqual(j["sujet"], "Devoir")
        XCTAssertEqual(j["message"], "Bonjour")
        XCTAssertEqual(EcrireFamille.intention(corps), EcrireFamille.intention(EcrireFamille.corps(eleveId: "e1", sujet: "Devoir", message: "Bonjour")))
        XCTAssertNotEqual(EcrireFamille.intention(corps), EcrireFamille.intention(EcrireFamille.corps(eleveId: "e2", sujet: "Devoir", message: "Bonjour")))
    }
}
