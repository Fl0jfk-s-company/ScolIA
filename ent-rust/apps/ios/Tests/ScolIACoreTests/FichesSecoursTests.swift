import XCTest
@testable import ScolIACore

/// Chiffrement factice réversible (le vrai, CryptoKit, ne se teste que sous iOS).
private final class ChiffreFaux: ChiffreFiches, @unchecked Sendable {
    var detruite = 0
    func chiffrer(_ clair: Data) throws -> Data { Data(clair.map { $0 ^ 0x5A }) }
    func dechiffrer(_ d: Data) throws -> Data { Data(d.map { $0 ^ 0x5A }) }
    func detruireCle() { detruite += 1 }
}

private final class Horloge: @unchecked Sendable {
    var t: Date
    init(_ t: Date) { self.t = t }
}

/// Fiches d'urgence hors ligne (SAN-223), miroir de `FichesSecoursTest.kt`.
final class FichesSecoursTests: XCTestCase {
    private let debut = ISO8601DateFormatter().date(from: "2027-04-08T06:00:00Z")!
    private let fin = ISO8601DateFormatter().date(from: "2027-04-11T18:00:00Z")!
    private let brut = #"""
    {"sortie_id":"s1","titre":"Voyage","efface_apres":"2027-04-11T18:00:00Z","note_pays":null,"numeros_pays":null,
     "fiches":[{"eleve_id":"e1","nom":"Martin","prenom":"Léa","classe":null,"date_naissance":null,"contexte":"sortie","niveau":"minimale",
     "joignables":[{"personne_id":"p1","nom":"Anne","relation":"mère","titulaire":true,"telephone":"06 39 98 00 01","telephone_2":null,"peut_recuperer":true}],
     "consignes":[],"trousses":[],"conduite_a_tenir":null,"consigne_direction":null,"soins_suspendus":null,"adultes_formes":[],
     "numeros":[],"consigne_generale":"","filigrane":"Fiche confidentielle, Julie"}]}
    """#

    private let cache = CacheMemoire()
    private let chiffre = ChiffreFaux()
    private lazy var horloge = Horloge(debut)
    private lazy var coffre: CoffreFichesSecours = {
        let h = horloge
        return CoffreFichesSecours(cache: cache, chiffre: chiffre, maintenant: { h.t })
    }()

    private func client(_ s: FauxServeur, jeton: String? = "jeton") -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { jeton }, appli: "ios/1.0.0 (build 1)")
    }

    private func recues(_ json: String? = nil) throws -> FichesRecues {
        let d = Data((json ?? brut).utf8)
        let f: FichesSecours = try client(FauxServeur([:])).decoder(d)
        return FichesRecues(fiches: f, brut: d)
    }

    private func suivi(_ etat: String, encadrant: Bool = true) -> (Int, String) {
        (200, #"{"sortie":{"etat":"\#(etat)"},"acces":{"porteur":false,"encadrant":\#(encadrant),"detail":true}}"#)
    }

    func testGardeChiffreeJusquALHeureDonnee() throws {
        XCTAssertTrue(coffre.garder(proprietaire: "e|u1", try recues()))
        let gardee = try XCTUnwrap(cache.lire(FichesSecoursRegles.cle("s1")))
        XCTAssertNotEqual(gardee.json, Data(brut.utf8))
        XCTAssertEqual(try chiffre.dechiffrer(gardee.json), Data(brut.utf8))
        XCTAssertEqual(coffre.liste("e|u1").map(\.sortieId), ["s1"])
        XCTAssertTrue(coffre.liste("e|u2").isEmpty)
        horloge.t = fin.addingTimeInterval(-1)
        XCTAssertNotNil(coffre.lire("s1"))
        horloge.t = fin
        XCTAssertNil(coffre.lire("s1"))
        XCTAssertTrue(coffre.liste("e|").isEmpty)
        XCTAssertEqual(cache.taille, 0)
    }

    func testPurgeEtFinDeSessionEffacent() throws {
        _ = coffre.garder(proprietaire: "e|u1", try recues())
        cache.purgerEchues(fin)
        XCTAssertEqual(cache.taille, 0)
        _ = coffre.garder(proprietaire: "e|u1", try recues())
        coffre.toutEffacer()
        XCTAssertEqual(cache.taille, 0)
        XCTAssertEqual(chiffre.detruite, 1)
    }

    func testHeurePasseeOuIllisibleRienNEstGarde() throws {
        horloge.t = fin
        XCTAssertFalse(coffre.garder(proprietaire: "e|u1", try recues()))
        horloge.t = debut
        XCTAssertFalse(coffre.garder(proprietaire: "e|u1", try recues(brut.replacingOccurrences(of: "2027-04-11T18:00:00Z", with: "bientot"))))
        XCTAssertEqual(cache.taille, 0)
        XCTAssertNil(FichesSecoursRegles.effacement("2027-04-11T18:00:00Z", maintenant: fin))
        XCTAssertEqual(FichesSecoursRegles.effacement("2027-09-01T00:00:00Z", maintenant: debut), debut.addingTimeInterval(DureeCache.plafondVoyage))
    }

    func testEtatsQuiConservent() {
        XCTAssertTrue(FichesSecoursRegles.aConserver(etat: "prete", voletClos: false))
        XCTAssertTrue(FichesSecoursRegles.aConserver(etat: "en_cours", voletClos: false))
        XCTAssertTrue(FichesSecoursRegles.aConserver(etat: "rentree", voletClos: false))
        XCTAssertFalse(FichesSecoursRegles.aConserver(etat: "rentree", voletClos: true))
        for e in ["close", "annulee", "preparation", "ouverte", ""] { XCTAssertFalse(FichesSecoursRegles.aConserver(etat: e, voletClos: false)) }
    }

    func testVerificationClotureEtRetraitEffacent() async throws {
        let cas: [[String: (Int, String)]] = [
            ["GET /voyages/s1": suivi("close")],
            ["GET /voyages/s1": suivi("en_cours", encadrant: false)],
            ["GET /voyages/s1": suivi("rentree"), "GET /sante/sorties/s1/recapitulatif": (200, #"{"volet_clos":true}"#)],
            ["GET /voyages/s1": (403, "non")],
            [:],
        ]
        for routes in cas {
            _ = coffre.garder(proprietaire: "e|u1", try recues())
            let efface = try await coffre.verifier(prefixe: "e|u1", client: client(FauxServeur(routes)))
            XCTAssertTrue(efface)
            XCTAssertEqual(cache.taille, 0)
        }
    }

    func testSansReseauOuServeurEnPanneGarde() async throws {
        _ = coffre.garder(proprietaire: "e|u1", try recues())
        let coupe = FauxServeur([:])
        coupe.horsLigne = true
        for s in [coupe, FauxServeur(["GET /voyages/s1": (500, "")]), FauxServeur(["GET /voyages/s1": suivi("prete")])] {
            let efface = try await coffre.verifier(prefixe: "e|u1", client: client(s))
            XCTAssertFalse(efface)
        }
        XCTAssertNotNil(coffre.lire("s1"))
        do {
            _ = try await coffre.verifier(prefixe: "e|u1", client: client(FauxServeur([:]), jeton: nil))
            XCTFail("session absente attendue")
        } catch ErreurApi.nonAuthentifie {}
    }

    func testRienDeSensibleDansLesDescriptions() throws {
        let f = try recues().fiches
        for texte in ["\(f)", String(reflecting: f), "\(f.fiches[0])"] {
            XCTAssertFalse(texte.contains("Martin") || texte.contains("06 39"), texte)
        }
    }

    func testFixturesDuContrat() async throws {
        try await ContratModule.verifier("sante_fiches_sortie", cas: [
            "fiches": { c in _ = try await c.fichesSecours("s1") },
            "volet": { c in _ = try await c.voletSortie("s1") },
        ])
    }
}
