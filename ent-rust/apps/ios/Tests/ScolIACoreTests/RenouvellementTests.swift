import XCTest
@testable import ScolIACore

/// Renouvellement de rentrée des accords (socle 18, lot FO8), miroir de `RenouvellementTest.kt`.
final class RenouvellementTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let planJson = """
    {"campagne":{"id":"c1","annee_scolaire":2027,"message":"Bonne rentrée.","ouverte_le":"2027-08-02T08:00:00Z","cloturee_le":null},
     "sujets":[{"eleve_id":"e1","prenom":"Léa","accords":[
       {"objet_code":"droit_image","libelle":"Droit à l'image","nature":"consentement","version_courante":2,"version_precedente":1,
        "texte_precedent":"Photos sur le site.","texte":"Photos sur le site et les réseaux.","texte_provisoire":false,"champ_futur":1,
        "usages":[{"code":"site","libelle":"Site","statut":"a_reprendre","ma_decision":true,"decide_le":"2026-10-01T10:00:00Z"},
                  {"code":"presse","libelle":"Presse","statut":"refuse","ma_decision":false,"decide_le":"2026-10-01T10:00:00Z"},
                  {"code":"reseaux","libelle":"Réseaux","statut":"nouveau","ma_decision":null,"decide_le":null}]}]}]}
    """

    func testDecodeLePlanEtNeReprendQueLesAccordsExpires() async throws {
        let s = FauxServeur(["GET /accords/renouvellement": (200, planJson)])
        let p = try await client(s).planRenouvellement()
        XCTAssertEqual(p.campagne?.message, "Bonne rentrée.")
        XCTAssertEqual(Renouvellement.aRenouveler(p), 1)
        let a = p.sujets[0].accords[0]
        XCTAssertEqual(a.textePrecedent, "Photos sur le site.")
        // Ni le refus ni l'usage nouveau ne sont repris à la place de la famille.
        XCTAssertEqual(Renouvellement.usagesAReprendre(a), ["site"])
        XCTAssertEqual(Renouvellement.libelleStatut("nouveau"), "Nouveau : à décider")
    }

    func testLeCorpsPorteLaVersionLueEtLaCleEstStable() async throws {
        let s = FauxServeur([
            "GET /accords/renouvellement": (200, planJson),
            "POST /accords/renouvellement/reprendre": (200, #"{"decision_id":"d1","decision":"accorde","qualite":"titulaire","version":2,"usages":[["site",true]]}"#),
        ])
        let a = try await client(s).planRenouvellement().sujets[0].accords[0]
        let c = Renouvellement.corps(a, eleveId: "e1")
        XCTAssertEqual(c, ReprendreBody(objetCode: "droit_image", eleveId: "e1", versionVue: 2, usages: ["site"]))
        XCTAssertEqual(Renouvellement.intention(c), "renouvellement:droit_image:e1:2:site")
        let m = try await client(s).reprendreChoix(c, cle: "k1")
        XCTAssertEqual(m.decision, "accorde")
    }
}
