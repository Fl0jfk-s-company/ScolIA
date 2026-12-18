import XCTest
@testable import ScolIACore

/// Fin de séance du cahier de textes (socle 20, C11), miroir de `FinSeanceTest.kt`.
final class FinSeanceTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let seancesJson = """
    [{"seance_id":"s1","jour":"2026-12-14","heure_debut":"08:00:00","heure_fin":"08:55:00","classe_id":"c1","classe":"4e B","matiere_libelle":"Maths","statut":"prevue",
      "contenu":{"id":"k1","seance_id":"s1","auteur":"M. Durand","contenu":"Théorème de Thalès","ressources":"Manuel p. 120","version":2,"pieces":[],"updated_at":"2026-12-14T09:00:00Z"},"nb_travaux":1,"champ_futur":1},
     {"seance_id":"s2","jour":"2026-12-14","heure_debut":"09:00:00","heure_fin":"09:55:00","classe_id":"c2","classe":"3e A","matiere_libelle":"Maths","statut":"prevue","contenu":null,"nb_travaux":0},
     {"seance_id":"s3","jour":"2026-12-14","heure_debut":"07:00:00","heure_fin":"07:55:00","classe":"6e C","matiere_libelle":"Maths","statut":"annulee","contenu":null,"nb_travaux":0}]
    """

    func liste() async throws -> [SeanceCahier] {
        let s = FauxServeur(["GET /cahier/seances?du=2026-12-14&au=2026-12-14": (200, seancesJson)])
        return try await client(s).seancesCahier(jour: "2026-12-14")
    }

    func testModulePourLeProfesseurQuiEcritAuCahier() {
        let droits = [Droit(action: "cahier.ecrire", portee: "mes_classes")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: droits).contient(.finSeance))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.lire", portee: "mes_classes")]).contient(.finSeance))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "etablissement")]).contient(.finSeance))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.finSeance))
        XCTAssertEqual(Capacites.espace(me: me("prof"), droits: droits).modules.last, .profil)
    }

    func testDecodeLesSeancesEtOrdonne() async throws {
        let l = try await liste()
        XCTAssertEqual(l.count, 3)
        XCTAssertEqual(l[0].contenu?.contenu, "Théorème de Thalès")
        XCTAssertEqual(FinSeance.ordonner(l.reversed()).map(\.seanceId), ["s1", "s2", "s3"])
        XCTAssertEqual(FinSeance.aRenseigner(l), 1)
    }

    func testLibelles() async throws {
        let l = try await liste()
        XCTAssertEqual(FinSeance.creneau(l[0]), "08h00 – 08h55")
        XCTAssertEqual(FinSeance.titreSeance(l[0]), "4e B · Maths")
        XCTAssertEqual(FinSeance.etat(l[0]), "Contenu renseigné · 1 travail donné")
        XCTAssertEqual(FinSeance.etat(l[1]), "À renseigner")
        XCTAssertEqual(FinSeance.etat(l[2]), "Séance annulée")
        XCTAssertFalse(FinSeance.saisissable(l[2]))
        XCTAssertEqual(FinSeance.jourLisible("2026-12-14"), "14/12/2026")
        XCTAssertEqual(FinSeance.libelleType("controle"), "Contrôle annoncé")
    }

    func testContenuControleEtModification() async throws {
        let l = try await liste()
        XCTAssertEqual(FinSeance.erreurContenu("  \n ", ""), "Dites ce qui a été fait en classe.")
        XCTAssertNil(FinSeance.erreurContenu("Thalès", ""))
        XCTAssertTrue(FinSeance.erreurContenu(String(repeating: "x", count: 8001), "")!.contains("8000"))
        XCTAssertTrue(FinSeance.erreurContenu("x", String(repeating: "y", count: 4001))!.contains("4000"))
        XCTAssertFalse(FinSeance.modifie(l[0], " Théorème de Thalès \r\n", "Manuel p. 120"))
        XCTAssertTrue(FinSeance.modifie(l[0], "Théorème de Thalès", "Manuel p. 121"))
        XCTAssertTrue(FinSeance.modifie(l[1], "Cours", ""))
    }

    func testTravailControleAvantEnvoi() {
        let bon = SaisieTravail(type: FinSeance.aFaire, titre: "Exercices", consigne: "N° 3 à 6 p. 121", pourLe: "16/12/2026", duree: "20")
        func e(_ t: SaisieTravail, seance: String = "2026-12-14") -> String? { FinSeance.erreurTravail(t, aujourdhui: "2026-12-14", jourSeance: seance) }
        XCTAssertNil(e(bon))
        var t = bon; t.titre = " "
        XCTAssertEqual(e(t), "Donnez un titre au travail.")
        t = bon; t.consigne = ""
        XCTAssertEqual(e(t), "Écrivez la consigne.")
        t = bon; t.type = "a_rendre"
        XCTAssertEqual(e(t), "Choisissez le type de travail.")
        t = bon; t.pourLe = "demain"
        XCTAssertTrue(e(t)!.hasPrefix("Date attendue"))
        t = bon; t.pourLe = "13/12/2026"
        XCTAssertEqual(e(t), "L'échéance ne peut pas être dans le passé.")
        t = bon; t.pourLe = "14/12/2026"
        XCTAssertEqual(e(t, seance: "2026-12-15"), "L'échéance ne peut pas précéder la séance.")
        t = bon; t.duree = "0"
        XCTAssertTrue(e(t)!.contains("1 à 600"))
        t.duree = "601"
        XCTAssertTrue(e(t)!.contains("1 à 600"))
        t.duree = "vingt"
        XCTAssertTrue(e(t)!.contains("entier"))
        t.duree = ""
        XCTAssertNil(e(t))
    }

    func testRenseignerEnvoieUnPutAvecLaCle() async throws {
        let s = FauxServeur(["PUT /cahier/seances/s2/contenu": (200, #"{"id":"k2","seance_id":"s2","auteur":"M. Durand","contenu":"Cours","ressources":"","version":1,"pieces":[],"updated_at":"2026-12-14T10:00:00Z"}"#)])
        let corps = FinSeance.corpsContenu("  Cours  ", "")
        let r = try await client(s).renseignerSeance("s2", corps, cle: "k1")
        XCTAssertEqual(r.version, 1)
        XCTAssertEqual(s.recues[0].entetes["Idempotency-Key"], "k1")
        let j = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: String]
        XCTAssertEqual(j["contenu"], "Cours")
        XCTAssertEqual(FinSeance.intentionContenu("s2", corps), FinSeance.intentionContenu("s2", FinSeance.corpsContenu("Cours", "")))
        XCTAssertNotEqual(FinSeance.intentionContenu("s2", corps), FinSeance.intentionContenu("s3", corps))
    }

    func testDonnerUnTravailDecodeLaCharge() async throws {
        let rep = #"""
        {"travail":{"id":"t1","seance_id":"s2","classe_id":"c2","groupe_id":null,"cible":"3e A","matiere_libelle":"Maths","auteur":"M. Durand","type_travail":"a_faire","titre":"Exercices","consigne":"N° 3","donne_le":"2026-12-14","pour_le":"2026-12-16","duree_estimee_min":20,"rendu_en_ligne":false,"date_limite":null,"acceptation_retard":true,"formats_acceptes":[],"version":1,"pieces":[]},
         "charge":{"jour":"2026-12-16","minutes":95,"nb_travaux":3,"nb_controles":1,"surcharge":true,"travaux":[]}}
        """#
        let s = FauxServeur(["POST /cahier/travaux": (201, rep)])
        let corps = FinSeance.corpsTravail(seanceId: "s2", SaisieTravail(type: FinSeance.aFaire, titre: " Exercices ", consigne: "N° 3", pourLe: "16/12/2026", duree: "20"))
        let r = try await client(s).donnerTravail(corps, cle: "k9")
        XCTAssertEqual(FinSeance.libelleResultatTravail(r), "« Exercices » est ajouté au cahier de textes de 3e A.")
        XCTAssertTrue(FinSeance.libelleCharge(r.charge).hasPrefix("Le 16/12/2026 : 95 min de travail, 3 travaux, 1 contrôle."))
        XCTAssertTrue(FinSeance.libelleCharge(r.charge).contains("déplacer l'échéance"))
        XCTAssertFalse(FinSeance.libelleCharge(ChargeJour(jour: "2026-12-16", minutes: 95, nbTravaux: 3, nbControles: 1, surcharge: false)).contains("déplacer"))
        let j = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: Any]
        XCTAssertEqual(Set(j.keys), ["seance_id", "type_travail", "titre", "consigne", "pour_le", "duree_estimee_min"])
        XCTAssertEqual(j["pour_le"] as? String, "2026-12-16")
        XCTAssertEqual(j["titre"] as? String, "Exercices")
        XCTAssertEqual(s.recues[0].entetes["Idempotency-Key"], "k9")
    }

    func testLaDureeAbsenteNEstPasEnvoyee() throws {
        let c = FinSeance.corpsTravail(seanceId: "s2", SaisieTravail(type: FinSeance.controle, titre: "DS", consigne: "Chapitre 4", pourLe: "2026-12-18", duree: ""))
        XCTAssertNil(c.dureeEstimeeMin)
        XCTAssertEqual(c.typeTravail, "controle")
        let j = try JSONSerialization.jsonObject(with: ApiClient.encodeur.encode(c)) as! [String: Any]
        XCTAssertNil(j["duree_estimee_min"])
    }
}
