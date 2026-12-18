import XCTest
@testable import ScolIACore

/// « À faire » (socle 29), miroir de `AFaireTest.kt`.
final class AFaireTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let liste = #"""
    {"taches":[
      {"id":"t1","nature":"autorisation","titre":"Sortie au musée","eleve_id":"e1","eleve_prenom":"Léa","priorite":"due","etat":"ouverte","echeance_le":"2026-03-05T10:00:00Z","nouveau":true,"action":{"type":"carte","libelle":"Répondre"},"annee":null},
      {"id":"t2","nature":"document","titre":"Fiche à compléter","eleve_id":null,"eleve_prenom":null,"priorite":"a_faire","etat":"en_attente","echeance_le":null,"nouveau":false,"action":{"type":"lien","libelle":"Ouvrir la fiche","lien":"/fiche"},"annee":null}],
     "groupes":[],"compteur":2,"mention":null}
    """#

    func testModulePourTousLesProfils() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.aFaire))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.aFaire))
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: []).contient(.aFaire))
    }

    func testListeEtLibelles() async throws {
        let s = FauxServeur(["GET /afaire": (200, liste)])
        let l = try await client(s).aFaire()
        let t = l.taches ?? []
        XCTAssertEqual(AFaire.resume(l), "2 choses à faire")
        XCTAssertEqual(AFaire.detail(t[0]), "À rendre · Léa · avant le 05/03/2026 · nouveau")
        XCTAssertEqual(AFaire.detail(t[1]), "À faire · en attente")
        XCTAssertTrue(AFaire.estCarte(t[0]))
        XCTAssertFalse(AFaire.estCarte(t[1]))
        XCTAssertEqual(AFaire.libelleLien(t[1]), "Ouvrir la fiche")
        XCTAssertNil(AFaire.libelleLien(t[0]))
        XCTAssertEqual(AFaire.resume(AFaireListe()), "Rien à faire pour le moment.")
    }

    func testApercuPuisConfirmationExplicite() async throws {
        let ap = #"{"tache_id":"t1","texte":"Vous autorisez la sortie.","champs":[{"code":"decision","libelle":"Votre réponse","obligatoire":true,"choix":["accepte","refuse"]}]}"#
        let s = FauxServeur([
            "POST /afaire/t1/apercu": (200, ap),
            "POST /afaire/t1/executer": (200, #"{"fait":true,"message":"Réponse enregistrée."}"#),
        ])
        let a = try await client(s).apercuAFaire("t1")
        XCTAssertFalse(AFaire.peutConfirmer(a, decision: nil, motif: ""))
        XCTAssertFalse(AFaire.peutConfirmer(a, decision: "peut-etre", motif: ""))
        XCTAssertTrue(AFaire.peutConfirmer(a, decision: "accepte", motif: ""))
        let corps = AFaire.execution(a, decision: "accepte", motif: "")
        XCTAssertEqual(corps, ExecutionAFaire(confirme: true, motif: nil, decision: "accepte"))
        let r = try await client(s).executerAFaire("t1", corps)
        XCTAssertEqual(r.fait, true)
    }

    func testFilesPrendreEtRelacher() async throws {
        let tuiles = #"{"tuiles":[{"code":"secretariat","libelle":"Secrétariat","origine":"afaire","ouvertes":3,"en_retard":1,"prises_par_moi":1,"prises_par_autres":1}]}"#
        let file = #"""
        {"code":"secretariat","libelle":"Secrétariat","deux_niveaux":false,"taches":[
          {"id":"a","titre":"Certificat","eleve_prenom":"Léa","priorite":"due","etat":"ouverte","echeance_le":null,"prises":[],"prepare_par":null},
          {"id":"b","titre":"Dérogation","eleve_prenom":null,"priorite":"a_faire","etat":"prise","echeance_le":null,"prises":[{"par_moi":true,"par":"Moi","niveau":"decider"}],"prepare_par":null},
          {"id":"c","titre":"Bourse","eleve_prenom":null,"priorite":"a_faire","etat":"prise","echeance_le":null,"prises":[{"par_moi":false,"par":"Camille D.","niveau":"decider"}],"prepare_par":null}]}
        """#
        let s = FauxServeur([
            "GET /afaire/files": (200, tuiles),
            "GET /afaire/files/secretariat": (200, file),
            "POST /afaire/a/prendre": (204, ""),
            "POST /afaire/b/relacher": (204, ""),
        ])
        let tuilesLues = try await client(s).mesFilesAFaire()
        let t = try XCTUnwrap(tuilesLues.tuiles?.first)
        XCTAssertEqual(AFaire.resumeTuile(t), "3 ouvertes · 1 en retard · 1 pour moi · 1 chez un collègue")
        let f = try await client(s).fileAFaire("secretariat").taches ?? []
        XCTAssertTrue(AFaire.peutPrendre(f[0])); XCTAssertFalse(AFaire.peutRelacher(f[0]))
        XCTAssertTrue(AFaire.peutRelacher(f[1])); XCTAssertFalse(AFaire.peutPrendre(f[1]))
        XCTAssertFalse(AFaire.peutPrendre(f[2])); XCTAssertFalse(AFaire.peutRelacher(f[2]))
        XCTAssertEqual(AFaire.prise(f[0]), "Personne")
        XCTAssertEqual(AFaire.prise(f[1]), "Vous")
        XCTAssertEqual(AFaire.detailFile(f[0]), "À rendre · Léa · Personne")
        try await client(s).prendreAFaire("a")
        try await client(s).relacherAFaire("b")
    }
}
