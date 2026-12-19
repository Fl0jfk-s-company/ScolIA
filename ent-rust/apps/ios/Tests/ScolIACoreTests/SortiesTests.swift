import XCTest
@testable import ScolIACore

/// Sorties et voyages, côté famille et élève (socle 42, lecture seule), miroir de `SortiesTest.kt`.
final class SortiesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let sorties = """
    [{"sortie_id":"s2","titre":"Séjour à Londres","debut":"2026-06-20T05:00:00Z","fin":"2026-06-23T16:00:00Z","destination":"etranger","destination_libelle":"Londres","point_rendez_vous":"Parking du lycée","etat":"ouverte","enfant_prenom":"Léa","etat_participant":"inscrit"},
     {"sortie_id":"s1","titre":"Musée d'histoire","debut":"2026-06-18T06:30:00Z","fin":"2026-06-18T15:00:00Z","destination":"proximite","destination_libelle":null,"point_rendez_vous":null,"etat":"prete","enfant_prenom":"Tom","etat_participant":"pret"},
     {"sortie_id":"s1","titre":"Musée d'histoire","debut":"2026-06-18T06:30:00Z","fin":"2026-06-18T15:00:00Z","destination":"proximite","etat":"prete","enfant_prenom":"Alice","etat_participant":"bloque"}]
    """

    func testModulePourLaFamilleEtLEleve() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.sorties))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.sorties))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.sorties))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testLectureEtOrdre() async throws {
        let s = FauxServeur(["GET /voyages/famille": (200, sorties)])
        let l = Sorties.ordonner(try await client(s).sortiesFamille())
        XCTAssertEqual(l.count, 3)
        XCTAssertEqual(l.map(\.enfantPrenom), ["Alice", "Tom", "Léa"])
    }

    func testHeuresDeParisEtPeriodes() {
        XCTAssertEqual(Sorties.dateHeure("2026-06-18T06:30:00Z"), "18/06/2026 à 08:30")
        XCTAssertEqual(Sorties.dateHeure("2026-06-18T06:30:00.123456Z"), "18/06/2026 à 08:30")
        XCTAssertEqual(Sorties.dateHeure("2026-12-15T09:00:00Z"), "15/12/2026 à 10:00")
        XCTAssertEqual(Sorties.dateHeure("illisible"), "illisible")
        XCTAssertEqual(Sorties.periode("2026-06-18T06:30:00Z", "2026-06-18T15:00:00Z"), "18/06/2026 de 08:30 à 17:00")
        XCTAssertEqual(Sorties.periode("2026-06-20T05:00:00Z", "2026-06-23T16:00:00Z"), "Du 20/06/2026 à 07:00 au 23/06/2026 à 18:00")
    }

    func testDetailsEtComplements() async throws {
        let s = FauxServeur(["GET /voyages/famille": (200, sorties)])
        let l = Sorties.ordonner(try await client(s).sortiesFamille())
        XCTAssertEqual(Sorties.titre(l[0]), "Musée d'histoire — Alice")
        XCTAssertEqual(Sorties.detail(l[0]), "18/06/2026 de 08:30 à 17:00 · Sortie de proximité · Prête au départ")
        XCTAssertEqual(Sorties.complements(l[0]), ["Alice : Dossier à compléter"])
        XCTAssertEqual(Sorties.detail(l[2]), "Du 20/06/2026 à 07:00 au 23/06/2026 à 18:00 · Londres · Inscriptions ouvertes")
        XCTAssertEqual(Sorties.complements(l[2]), ["Rendez-vous : Parking du lycée", "À l'étranger", "Léa : Inscrit"])
    }

    func testLibellesConnusEtInconnus() {
        XCTAssertEqual(Sorties.libelleParticipant("liste_attente"), "Sur liste d'attente")
        XCTAssertEqual(Sorties.libelleParticipant("remis"), "Remis à la famille")
        XCTAssertEqual(Sorties.libelleParticipant("autre"), "autre")
        XCTAssertEqual(Sorties.libelleParticipant("propose"), "Proposé : inscription à confirmer")
        XCTAssertEqual(Sorties.libelleEtatSortie("en_cours"), "En cours")
        XCTAssertEqual(Sorties.libelleDestination("frontalier"), "Pays frontalier")
    }

    func testDetailFamilleLimiteAuxChampsFamille() async throws {
        let s = FauxServeur(["GET /voyages/famille/s2": (200, """
        {"sortie_id":"s2","titre":"Séjour à Londres","objectifs":"Pratiquer l'anglais","nature":"facultative","forme":"voyage","destination":"etranger","pays":"Royaume-Uni","destination_libelle":"Londres","programme_libelle":"Visites et cours","debut":"2026-06-20T05:00:00Z","fin":"2026-06-23T16:00:00Z","point_rendez_vous":"Parking du lycée","consignes_transport":"Car à 6 h","etat":"ouverte","inscription_limite":"2026-06-05","paiement_modalites":"Trois chèques à l'ordre de l'association","prix_centimes":45050,"cheques_vacances":true,"places_restantes":3,"documents_demandes":["autorisation_participation","autorisation_soins","droit_image"],"etapes":[{"type":"depart","debut":"2026-06-20T05:00:00Z","fin":null,"lieu":"Lycée"},{"type":"visite","debut":"2026-06-21T08:00:00Z","fin":null,"lieu":null}]}
        """)])
        let d = try await client(s).detailSortieFamille("s2")
        XCTAssertEqual(Sorties.lignesDetail(d), [
            "Du 20/06/2026 à 07:00 au 23/06/2026 à 18:00", "Londres (Royaume-Uni)", "Sortie facultative",
            "Objectifs : Pratiquer l'anglais", "Programme : Visites et cours", "Rendez-vous : Parking du lycée",
            "Transport : Car à 6 h", "Coût : 450,50 € (chèques-vacances acceptés)",
            "Paiement : Trois chèques à l'ordre de l'association", "Inscriptions jusqu'au 05/06/2026", "3 places restantes",
            "Documents demandés : Autorisation de participation, Autorisation de soins, Droit à l'image",
        ])
        XCTAssertEqual(d.etapes.map(Sorties.ligneEtape), ["20/06/2026 à 07:00 · Départ · Lycée", "21/06/2026 à 10:00 · Visite"])
    }

    func testPrixEtPlaces() {
        XCTAssertEqual(Sorties.prix(nil), "Prix non annoncé")
        XCTAssertEqual(Sorties.prix(5), "0,05 €")
        XCTAssertEqual(Sorties.prix(1200), "12,00 €")
        XCTAssertEqual(Sorties.placesRestantes(0), "Complet")
        XCTAssertEqual(Sorties.placesRestantes(1), "1 place restante")
        XCTAssertNil(Sorties.placesRestantes(nil))
    }
}
