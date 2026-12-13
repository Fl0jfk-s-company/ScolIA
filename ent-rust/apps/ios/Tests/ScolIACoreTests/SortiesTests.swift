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
        XCTAssertEqual(Sorties.libelleEtatSortie("en_cours"), "En cours")
        XCTAssertEqual(Sorties.libelleDestination("frontalier"), "Pays frontalier")
    }
}
