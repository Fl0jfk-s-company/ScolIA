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

    func testMesElectionsEtSeancesSeDecodent() async throws {
        let s = FauxServeur([
            "GET /mes-instances/elections": (200, try fixture("mes_elections")),
            "GET /mes-instances/seances": (200, try fixture("mes_seances")),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let m = try await c.mesElections()[0]
        XCTAssertEqual(Instances.libelleEtatElection(m.election.etat), "Résultats proclamés")
        XCTAssertEqual(m.elus.first?.nom, "Martin Claire")
        let d = try await c.mesSeances()[0]
        XCTAssertEqual(Instances.libellePoint(d.points[0]), "Voyage à Rome : adopté")
    }

    func testAnnuaireAccordsEtProjetsSeDecodent() async throws {
        let s = FauxServeur([
            "GET /elus/annuaire": (200, try fixture("annuaire_elus")),
            "GET /elus/mes-accords": (200, try fixture("mes_accords")),
            "GET /mes-projets-eleves": (200, try fixture("mes_projets_eleves")),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let annuaire = try await c.annuaireElus()
        XCTAssertEqual(annuaire.elus.first?.nom, "Nadia Petit")
        let accords = try await c.mesAccordsAssociations()
        XCTAssertEqual(accords.accords.first?.accorde, false)
        let projets = try await c.mesProjetsEleves()
        XCTAssertEqual(projets.projets.first?.titre, "Foyer des élèves")
    }

    func testRepresentantsEtVoteDeSeanceSeDecodent() async throws {
        let s = FauxServeur([
            "GET /representants": (200, try fixture("representants")),
            "GET /vote-seance/mes-votes": (200, try fixture("mes_votes_seance")),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let e = try await c.espaceRepresentants()
        XCTAssertEqual(e.fils.first?.sujet, "Cantine")
        XCTAssertNil(e.destinations.last?.classeId)
        let v = try await c.mesVotesSeance()
        XCTAssertTrue(v.actif)
        XCTAssertEqual(v.scrutins.first?.mesVoix, 1)
    }
}
