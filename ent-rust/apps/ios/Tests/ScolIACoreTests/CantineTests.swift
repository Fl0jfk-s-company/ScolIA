import XCTest
@testable import ScolIACore

/// Menus de la cantine (socle 40, lecture seule), miroir de `CantineTest.kt`.
final class CantineTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let menus = """
    [{"id":"m2","jour":"2026-12-15","entree":"Salade verte","plat":"Poulet rôti","dessert":"Compote","notes":"Menu végétarien disponible","publie":true},
     {"id":"m1","jour":"2026-12-14","entree":"","plat":"Gratin de pâtes","dessert":"Yaourt","notes":"","publie":true},
     {"id":"m3","jour":"2026-12-16","entree":"Soupe","plat":"Poisson","dessert":"Fruit","notes":"","publie":false}]
    """

    func testModulePourLaFamilleEtLEleve() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.cantine))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.cantine))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.cantine))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testSemaineDuLundiAuDimanche() {
        XCTAssertTrue(Cantine.semaine("2026-12-16") == ("2026-12-14", "2026-12-20"))
        XCTAssertTrue(Cantine.semaine("2026-12-14") == ("2026-12-14", "2026-12-20"))
        XCTAssertTrue(Cantine.semaine("2026-12-20") == ("2026-12-14", "2026-12-20"))
        XCTAssertTrue(Cantine.semaine("2026-12-16", decalage: 1) == ("2026-12-21", "2026-12-27"))
        XCTAssertTrue(Cantine.semaine("2026-12-16", decalage: -1) == ("2026-12-07", "2026-12-13"))
        XCTAssertTrue(Cantine.semaine("2026-12-30") == ("2026-12-28", "2027-01-03"))
    }

    func testAujourdhuiEstLeJourDeParis() {
        // 23 h 30 UTC le 14 décembre = 00 h 30 le 15 à Paris.
        let d = ISO8601DateFormatter().date(from: "2026-12-14T23:30:00Z")!
        XCTAssertEqual(Cantine.aujourdhui(d), "2026-12-15")
    }

    func testLibellesEnFrancais() {
        XCTAssertEqual(Cantine.libelleJour("2026-12-14"), "Lundi 14 décembre")
        XCTAssertEqual(Cantine.libelleJour("2026-08-01"), "Samedi 1 août")
        XCTAssertEqual(Cantine.libelleJour("illisible"), "illisible")
        XCTAssertEqual(Cantine.libelleSemaine("2026-12-14"), "Semaine du 14 au 20 décembre")
        XCTAssertEqual(Cantine.libelleSemaine("2026-12-28"), "Semaine du 28 décembre au 3 janvier")
    }

    func testMenusPubliesTriesEtLignes() async throws {
        let s = FauxServeur(["GET /menus-cantine?debut=2026-12-14&fin=2026-12-20": (200, menus)])
        let l = Cantine.publies(try await client(s).menusCantine(debut: "2026-12-14", fin: "2026-12-20"))
        XCTAssertEqual(l.map(\.id), ["m1", "m2"])
        XCTAssertEqual(Cantine.lignes(l[0]), ["Plat : Gratin de pâtes", "Dessert : Yaourt"])
        XCTAssertEqual(Cantine.lignes(l[1]), ["Entrée : Salade verte", "Plat : Poulet rôti", "Dessert : Compote", "Menu végétarien disponible"])
    }

    func testUnMenuParJour() {
        let a = MenuCantine(id: "a", jour: "2026-12-14", plat: "Ancien")
        let b = MenuCantine(id: "b", jour: "2026-12-14", plat: "Nouveau")
        XCTAssertEqual(Cantine.publies([a, b]).map(\.id), ["b"])
    }
}
