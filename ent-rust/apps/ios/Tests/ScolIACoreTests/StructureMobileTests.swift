import XCTest
@testable import ScolIACore

/// Structure sur mobile (socle 5), miroir de `StructureMobileTest.kt`.
final class StructureMobileTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func dateFr(_ j: String) -> String { j.split(separator: "-").reversed().joined(separator: "/") }

    func testMesEnseignementsDecodeLaReponseDuServeur() async throws {
        let s = FauxServeur(["GET /referentiel/mes-enseignements?jour=2026-12-11": (200, """
            [{"service_id":"s1","nature":"groupe","classe_id":"c1","groupe_id":"g1","cible_code":"4B-ALL","classe_code":"4B","matiere_id":"m1",
              "matiere_libelle":"Allemand","effectif":12,"professeur_principal":false,"libelle":"Allemand · 4B-ALL (groupe)","cours_id":null,"champ_futur":1},
             {"service_id":"s2","nature":"classe","cible_code":"4B","classe_code":"4B","matiere_libelle":"Maths","effectif":1,"professeur_principal":true,"libelle":""}]
            """)])
        let l = try await client(s).mesEnseignements("2026-12-11")
        XCTAssertEqual(StructureMobile.titre(l[0]), "Allemand · 4B-ALL (groupe)")
        XCTAssertEqual(StructureMobile.detail(l[0]), "Groupe — 12 élèves")
        XCTAssertEqual(StructureMobile.titre(l[1]), "Maths · 4B")
        XCTAssertEqual(StructureMobile.detail(l[1]), "Classe entière — 1 élève — professeur principal")
    }

    func testLeCalendrierRegroupeLesJoursConsecutifs() async throws {
        let s = FauxServeur(["GET /referentiel/calendrier?du=2026-12-11&au=2027-04-10": (200, """
            [{"jour":"2026-12-19","kind":"vacances","libelle":"Vacances de Noël","origine":"vacances"},
             {"jour":"2026-12-20","kind":"vacances","libelle":"Vacances de Noël","origine":"vacances"},
             {"jour":"2026-12-21","kind":"vacances","libelle":"Vacances de Noël","origine":"vacances"},
             {"jour":"2027-01-15","kind":"banalise","libelle":"Journée pédagogique","site_id":null,"origine":"jour"},
             {"jour":"2026-12-25","kind":"ferie","libelle":"Noël","origine":"jour"},
             {"jour":"jour-invalide","kind":"ferie","libelle":"x"}]
            """)])
        let p = StructureMobile.periodes(try await client(s).calendrierEtablissement(du: "2026-12-11", au: "2027-04-10"))
        XCTAssertEqual(p.map(\.libelle), ["Vacances de Noël", "Noël", "Journée pédagogique"])
        XCTAssertEqual(StructureMobile.quand(p[0], dateFr: dateFr), "du 19/12/2026 au 21/12/2026")
        XCTAssertEqual(StructureMobile.quand(p[1], dateFr: dateFr), "25/12/2026")
        XCTAssertEqual(StructureMobile.libelleKind("ferie"), "Jour férié")
        XCTAssertEqual(StructureMobile.libelleKind("inconnu"), "inconnu")
    }

    func testDeuxJoursDeLibellesDifferentsNeFusionnentPas() {
        let p = StructureMobile.periodes([JourCalendrier(jour: "2027-02-01", kind: "ferme", libelle: "Neige"),
                                          JourCalendrier(jour: "2027-02-02", kind: "ferme", libelle: "Travaux")])
        XCTAssertEqual(p.count, 2)
    }
}
