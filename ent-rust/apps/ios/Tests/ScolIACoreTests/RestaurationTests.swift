import XCTest
@testable import ScolIACore

/// Restauration (socle 40), miroir de `RestaurationTest.kt` : JSON tel que le serveur le sérialise, requêtes émises, règles d'écran.
final class RestaurationTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func corps(_ r: RequeteHttp) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: r.corps ?? Data()) as? [String: Any] ?? [:]
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func testLesMenusPublies() async throws {
        let s = FauxServeur(["GET /menus-cantine?debut=2026-12-07&fin=2026-12-11": (200, """
        [{"id":"m1","jour":"2026-12-07","entree":"Salade","plat":"Poulet","dessert":"","notes":"Sans porc","publie":true,"champ_futur":1},
         {"id":"m2","jour":"2026-12-08","entree":"","plat":"Pâtes","dessert":"Fruit","notes":"","publie":false}]
        """)])
        let l = try await client(s).menusCantine(debut: "2026-12-07", fin: "2026-12-11")
        let lundi = try XCTUnwrap(Restauration.date("2026-12-07"))
        let m = try XCTUnwrap(Restauration.menuDuJour(l, lundi))
        XCTAssertEqual(Restauration.lignes(m).map(\.1), ["Salade", "Poulet"])
        XCTAssertEqual(m.notes, "Sans porc")
        XCTAssertNil(Restauration.menuDuJour(l, Restauration.ajouterJours(lundi, 1)), "un brouillon n'est pas montré")
    }

    func testLaSemaineVaDuLundiAuVendredi() throws {
        let jeudi = try XCTUnwrap(Restauration.date("2026-12-10"))
        let l = Restauration.lundi(jeudi)
        XCTAssertEqual(Restauration.iso(l), "2026-12-07")
        XCTAssertEqual(Restauration.joursOuvres(l).count, 5)
        XCTAssertEqual(Restauration.libelleJour(l), "lundi 07/12")
    }

    func testLeCalendrierDesDroits() async throws {
        let s = FauxServeur(["GET /eleves/e1/repas/droits?du=2026-12-07&au=2026-12-11": (200, """
        [{"jour":"2026-12-07","activite_id":"a1","statut":"du","cause":null,"causes":[],"explication":"Repas prévu au forfait"},
         {"jour":"2026-12-08","activite_id":"a1","statut":"non_du","cause":"voyage","causes":["voyage"],"explication":"Pas de repas : voyage"}]
        """)])
        let l = try await client(s).droitsRepas("e1", du: "2026-12-07", au: "2026-12-11")
        XCTAssertEqual(Restauration.libelleStatut(l[0].statut), "Repas prévu")
        XCTAssertEqual(Restauration.libelleCause(try XCTUnwrap(l[1].cause)), "Voyage")
        XCTAssertEqual(l[1].explication, "Pas de repas : voyage")
    }

    func testLaDispenseEnvoieUneCauseCodeeSansTexteLibre() async throws {
        XCTAssertNil(Restauration.erreurDispense("panier_fourni"))
        XCTAssertNotNil(Restauration.erreurDispense("voyage"), "les causes des socles sources ne se posent pas à la main")
        let c = Restauration.corpsDispense("a1", "2026-12-08T00:00:00Z", "rendez_vous")
        XCTAssertEqual(c.jour, "2026-12-08")
        let s = FauxServeur(["POST /eleves/e1/repas/dispenses": (201, #"{"id":"d1","eleve_id":"e1","activite_id":"a1","jour":"2026-12-08","motif":"rendez_vous","cause":"rendez_vous","cause_libelle":"rendez-vous","source":"parent","annulee":false}"#)])
        let d = try await client(s).poserDispenseRepas("e1", c, cle: "k1")
        XCTAssertEqual(d.id, "d1")
        let r = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(r.entetes["Idempotency-Key"], "k1")
        let b = try corps(r)
        XCTAssertEqual(b["cause"] as? String, "rendez_vous")
        XCTAssertEqual(b["activite_id"] as? String, "a1")
        XCTAssertNil(b["motif"])
        XCTAssertNotEqual(Restauration.intentionDispense("e1", c), Restauration.intentionDispense("e1", PoserDispenseBody(activiteId: "a1", jour: "2026-12-08", cause: "autre")))
    }

    func testLesDispensesAVenirEtL_annulation() async throws {
        let s = FauxServeur([
            "GET /eleves/e1/repas/dispenses": (200, """
            [{"id":"d1","eleve_id":"e1","activite_id":"a1","jour":"2026-12-09","cause":"autre","source":"parent","annulee":false},
             {"id":"d2","eleve_id":"e1","activite_id":"a1","jour":"2026-12-02","cause":"autre","source":"parent","annulee":false},
             {"id":"d3","eleve_id":"e1","activite_id":"a1","jour":"2026-12-10","cause":"autre","source":"parent","annulee":true}]
            """),
            "POST /eleves/e1/repas/dispenses/d1/annuler": (200, #"{"id":"d1","eleve_id":"e1","activite_id":"a1","jour":"2026-12-09","cause":"autre","source":"parent","annulee":true}"#),
        ])
        let c = client(s)
        let l = try await c.dispensesRepas("e1")
        let lundi = try XCTUnwrap(Restauration.date("2026-12-07"))
        XCTAssertEqual(Restauration.dispensesAVenir(l, aujourdhui: lundi).map(\.id), ["d1"])
        XCTAssertNotNil(Restauration.dispenseDuJour(l, activiteId: "a1", jour: "2026-12-09"))
        XCTAssertNil(Restauration.dispenseDuJour(l, activiteId: "a1", jour: "2026-12-10"), "une dispense annulée ne compte plus")
        let annulee = try await c.annulerDispenseRepas("e1", "d1", cle: "k2")
        XCTAssertTrue(annulee.annulee)
    }

    func testLesActivitesDecodent() async throws {
        let s = FauxServeur(["GET /repas/activites": (200, #"[{"id":"a1","code":"midi","libelle":"Déjeuner","kind":"demi_pension","actif":true}]"#)])
        let l = try await client(s).activitesRepas()
        XCTAssertEqual(l[0].libelle, "Déjeuner")
    }

    func testLesRepasSeMontrentAuxElevesEtAuxFamillesSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.repas))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.repas))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes")]).contient(.repas))
    }

    let allergenes = """
    [{"menu_id":"m1","jour":"2026-12-07","publie":true,"lignes":[
      {"ligne":"entree","declare":true,"presents":["celeri","moutarde"],"traces":["gluten"]},
      {"ligne":"plat","declare":true,"presents":[],"traces":[]},
      {"ligne":"dessert","declare":false,"presents":[],"traces":[]}]},
     {"menu_id":"m2","jour":"2026-12-08","publie":false,"lignes":[]}]
    """

    func testLesAllergenesSeLisentSansConfondreNonRenseigneEtAucun() async throws {
        let s = FauxServeur(["GET /menus-cantine/allergenes?debut=2026-12-07&fin=2026-12-11": (200, allergenes)])
        let l = try await client(s).allergenesMenus(debut: "2026-12-07", fin: "2026-12-11")
        let lundi = try XCTUnwrap(Restauration.date("2026-12-07"))
        let m = try XCTUnwrap(Restauration.allergenesDuJour(l, lundi))
        XCTAssertEqual(Restauration.texteAllergenes(m.lignes[0]), "Contient : Céleri, Moutarde · Traces possibles : Gluten")
        XCTAssertEqual(Restauration.texteAllergenes(m.lignes[1]), "Aucun allergène déclaré")
        XCTAssertEqual(Restauration.texteAllergenes(m.lignes[2]), "Allergènes non renseignés")
        XCTAssertNil(Restauration.allergenesDuJour(l, Restauration.ajouterJours(lundi, 1)), "un brouillon n'est pas montré")
        XCTAssertEqual(Restauration.allergenes.count, 14)
        XCTAssertTrue(Restauration.allergenes.allSatisfy { Restauration.libelleAllergene($0) != $0 })
    }

    func testLeFiltrePersonnelSignaleEtResteLocal() async throws {
        let s = FauxServeur(["GET /menus-cantine/allergenes?debut=2026-12-07&fin=2026-12-11": (200, allergenes)])
        let m = try await client(s).allergenesMenus(debut: "2026-12-07", fin: "2026-12-11")[0]
        XCTAssertTrue(Restauration.lignesASignaler(m, filtre: []).isEmpty, "sans filtre, rien n'est signalé")
        XCTAssertEqual(Restauration.lignesASignaler(m, filtre: ["gluten"]).map(\.ligne), ["entree", "dessert"], "traces comprises, non renseigné compris")
        XCTAssertEqual(Restauration.lignesASignaler(m, filtre: ["lait"]).map(\.ligne), ["dessert"], "non renseigné : on ne peut pas affirmer")
        let t = Restauration.filtreVersTexte(["lait", "gluten", "inconnu"])
        XCTAssertEqual(t, "gluten,lait")
        XCTAssertEqual(Restauration.filtreDepuisTexte(t), ["gluten", "lait"])
        XCTAssertEqual(Restauration.filtreDepuisTexte(nil), [])
        XCTAssertEqual(s.recues.count, 1, "le filtre n'émet aucune requête")
    }
}
