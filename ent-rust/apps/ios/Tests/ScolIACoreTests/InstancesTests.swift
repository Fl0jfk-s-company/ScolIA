import XCTest
@testable import ScolIACore

/// Instances (socle 46, lecture seule) : miroir de `InstancesTest.kt`, sur les fixtures `contrat/mobile/instances/`.
final class InstancesTests: XCTestCase {
    static let dossier = ContratMb2Tests.dossier.appendingPathComponent("instances")

    func fixture(_ nom: String) throws -> String {
        try String(contentsOf: Self.dossier.appendingPathComponent("\(nom).json"), encoding: .utf8)
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testAnneeInstancesEtCompositionSeDecodent() async throws {
        let s = FauxServeur([
            "GET /instances/annee-courante": (200, try fixture("annee_courante")),
            "GET /instances?annee=a%201": (200, try fixture("instances")),
            "GET /instances/i%201/composition?date=2026-12-13": (200, try fixture("composition")),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let annee = try await c.anneeCouranteInstances()
        XCTAssertEqual(annee?.libelle, "2026-2027")
        let liste = try await c.instancesDeLAnnee("a 1")
        XCTAssertEqual(liste.first?.libelle, "Conseil d'administration")
        let compo = try await c.compositionInstance("i 1", date: "2026-12-13")
        XCTAssertEqual(compo.vacants, 1)
        XCTAssertEqual(Instances.libelleComposition(compo), "Composition incomplète : 1 siège(s) vacant(s)")
    }

    func testMesMandatsSeDecodentEtSeLibellent() async throws {
        let s = FauxServeur(["GET /mandats/mes": (200, try fixture("mes_mandats"))])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let m = try await c.mesMandatsInstances()
        XCTAssertEqual(Instances.libelleMandat(m[0]), "Titulaire · Élu · depuis le 2026-09-15, jusqu'au 2027-08-31")
        XCTAssertEqual(Instances.libelleFondement("inconnu"), "Fondement à préciser")
    }

    func testVisibleDuPersonnelQuiLitLesInstancesSeulement() {
        let droit = [Droit(action: "instances.lire", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: droit).contient(.instances))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.instances))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: droit).contient(.instances))
    }
}
