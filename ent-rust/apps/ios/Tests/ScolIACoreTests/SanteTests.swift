import XCTest
@testable import ScolIACore

/// Santé (socle 34, mobile S11), miroir de `SanteTest.kt` : JSON tel que le serveur le sérialise, requêtes émises, règles de saisie.
final class SanteTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func corps(_ r: RequeteHttp) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: r.corps ?? Data()) as? [String: Any] ?? [:]
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let file = """
    {"infirmerie":{"ouverte":false,"cause":"fermeture","fermeture":{"id":"f1","debut":"2026-12-05T08:00:00Z","fin_prevue":null,"motif":"réunion"},"consigne":"Appeler le 15"},
     "en_route":[{"id":"m1","eleve_id":"e1","eleve_nom":"Léa Durand","classe":"6A","origine":"classe","urgent":true,"envoye_le":"2026-12-05T09:10:00Z","champ_futur":1}],
     "presents":[{"id":"m2","eleve_id":"e2","eleve_nom":"Tom Martin","classe":null,"arrivee_le":"2026-12-05T09:00:00Z","repos_jusqua":"2026-12-05T10:00:00Z"}]}
    """

    func testLaFileDecodeEtLesAbsentsPrennentLeurDefaut() async throws {
        let s = FauxServeur(["GET /sante/mouvements/file": (200, file)])
        let f = try await client(s).fileInfirmerie()
        XCTAssertFalse(f.infirmerie.ouverte)
        XCTAssertEqual(Sante.libelleCause(f.infirmerie.cause), "Infirmerie fermée")
        XCTAssertEqual(f.enRoute.count, 1)
        XCTAssertTrue(f.enRoute[0].urgent)
        XCTAssertEqual(f.presents[0].eleveNom, "Tom Martin")
        XCTAssertFalse(f.presents[0].confidentiel)
        XCTAssertTrue(f.aValider.isEmpty)
    }

    func testEtatDeLInfirmerie() async throws {
        let s = FauxServeur(["GET /sante/infirmerie/etat": (200, #"{"ouverte":true}"#)])
        let e = try await client(s).etatInfirmerie()
        XCTAssertTrue(e.ouverte)
        XCTAssertNil(e.cause)
        XCTAssertEqual(Sante.libelleCause(nil), "")
    }

    func testArriveeEnvoieL_eleveEtLaCle() async throws {
        let s = FauxServeur(["POST /sante/mouvements/arrivees": (201, #"{"id":"m1","eleve_id":"e1","issue":null}"#)])
        let m = try await client(s).enregistrerArrivee(ArriveeBody(eleveId: "e1"), cle: "k1")
        XCTAssertEqual(m.id, "m1")
        let r = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(r.entetes["Idempotency-Key"], "k1")
        XCTAssertEqual(try corps(r)["eleve_id"] as? String, "e1")
        XCTAssertEqual(try corps(r)["confidentiel"] as? Bool, false)
    }

    func testIssueExigeLeNumeroPourLesSecoursEtRienPourLesAutres() async throws {
        XCTAssertNil(Sante.erreurIssue("retour_classe", nil))
        XCTAssertNil(Sante.erreurIssue("secours", "15"))
        XCTAssertNotNil(Sante.erreurIssue("secours", nil))
        XCTAssertNotNil(Sante.erreurIssue("secours", "17"))
        XCTAssertNotNil(Sante.erreurIssue("retour_classe", "15"))
        XCTAssertNotNil(Sante.erreurIssue("domicile", nil), "la remise se fait sur le web")
        XCTAssertNil(Sante.corpsIssue("retour_classe", "15").secoursNumero)
        XCTAssertEqual(Sante.corpsIssue("secours", "15").secoursNumero, "15")
        let s = FauxServeur(["POST /sante/mouvements/m1/issue": (200, #"{"id":"m1","eleve_id":"e1","issue":"secours"}"#)])
        _ = try await client(s).poserIssue("m1", Sante.corpsIssue("secours", "15"))
        let c = try corps(try XCTUnwrap(s.recues.first))
        XCTAssertEqual(c["issue"] as? String, "secours")
        XCTAssertEqual(c["secours_numero"] as? String, "15")
    }

    func testIssueSansNumeroNEnvoieAucuneCleNumero() async throws {
        let s = FauxServeur(["POST /sante/mouvements/m1/issue": (200, #"{"id":"m1","eleve_id":"e1","issue":"retour_classe"}"#)])
        _ = try await client(s).poserIssue("m1", Sante.corpsIssue("retour_classe", nil))
        XCTAssertNil(try corps(try XCTUnwrap(s.recues.first))["secours_numero"])
    }

    func testLesIssuesGravesDemandentUneConfirmation() {
        XCTAssertFalse(Sante.issueGrave("retour_classe"))
        XCTAssertTrue(Sante.issueGrave("secours") && Sante.issueGrave("parti_sans_autorisation") && Sante.issueGrave("non_arrive"))
        XCTAssertTrue(Sante.issues.allSatisfy { Sante.libelleIssue($0) != $0 })
        XCTAssertNotEqual(Sante.intentionIssue("m1", IssueBody(issue: "secours", secoursNumero: "15")),
                          Sante.intentionIssue("m1", IssueBody(issue: "secours", secoursNumero: "18")))
        XCTAssertNotEqual(Sante.intentionArrivee(ArriveeBody(eleveId: "e1")), Sante.intentionArrivee(ArriveeBody(eleveId: "e1", confidentiel: true)))
    }

    func testLePaiDUnEleveSansPaiEstNilEtUnPaiSeLit() async throws {
        let sans = FauxServeur(["GET /sante/eleves/e1/pai-v2": (200, "null")])
        let rien = try await client(sans).paiDeLEleve("e1")
        XCTAssertNil(rien)
        let pai = """
        {"id":"p1","eleve_id":"e1","etat":"en_vigueur","origine":"autre_etablissement","version_en_vigueur":1,"du":"2026-09-01","au":null,
         "echeance":"2027-06-30","lecture":"titulaire","soins_suspendus":false,"couvert_jusqu":null,
         "versions":[{"version":2,"statut":"a_signer","ordonnance_requise":true,"cree_le":"2026-12-01T10:00:00Z",
           "signatures":[{"partie":"medecin","mode":"s2","signe_le":"2026-12-02T10:00:00Z","signataire_nom":null,"moi":false}],"manquantes":["titulaire"]},
           {"version":1,"statut":"en_vigueur","ordonnance_requise":false,"cree_le":"2026-09-01T10:00:00Z","signatures":[],"manquantes":[]}]}
        """
        let s = FauxServeur(["GET /sante/eleves/e1/pai-v2": (200, pai)])
        let paiLu = try await client(s).paiDeLEleve("e1")
        let p = try XCTUnwrap(paiLu)
        XCTAssertEqual(Sante.libelleEtatPai(p.etat), "En vigueur")
        let v = try XCTUnwrap(Sante.versionAffichee(p))
        XCTAssertEqual(v.version, 2)
        XCTAssertEqual(Sante.manquantes(v), ["Responsable légal"])
        XCTAssertEqual(Sante.libellePartie(v.signatures[0].partie), "Médecin")
    }

    func testLeRegistreDecodeEtSignaleCeQuiDemandeUneAction() async throws {
        let s = FauxServeur(["GET /sante/pai-v2/registre": (200, """
        [{"id":"p1","eleve_id":"e1","nom":"Durand","prenom":"Léa","classe":"6A","etat":"en_vigueur","version_a_signer":2,"echeance":"2027-06-30","ordonnance_requise":true,"a_regulariser":false,"soins_suspendus":false},
         {"id":"p2","eleve_id":"e2","nom":"Martin","prenom":"Tom","classe":null,"etat":"en_vigueur","version_a_signer":null,"echeance":null,"ordonnance_requise":false,"a_regulariser":false,"soins_suspendus":false}]
        """)])
        let r = try await client(s).registrePai()
        XCTAssertEqual(r.count, 2)
        XCTAssertTrue(Sante.aTraiter(r[0]))
        XCTAssertFalse(Sante.aTraiter(r[1]))
    }

    func testLesCheminsDeSanteSontHorsCache() {
        XCTAssertEqual(Sante.prefixeChemins, "/sante/")
    }

    func testL_infirmerieSeMontreAQuiSaisitLeRegistreEtLePaiAuxElevesEtFamilles() {
        let inf = Capacites.espace(me: me("infirmerie"), droits: [Droit(action: "sante.registre.saisir", portee: "etablissement")])
        XCTAssertTrue(inf.contient(.infirmerie))
        XCTAssertFalse(inf.contient(.monPai))
        let prof = Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes")])
        XCTAssertFalse(prof.contient(.infirmerie), "un professeur n'a pas la file de l'infirmerie")
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.monPai))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.monPai))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.infirmerie))
        XCTAssertEqual(inf.modules.last, .profil)
    }
}
